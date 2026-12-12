#!/usr/bin/env bash
# Uruchamiane W GOŚCIU "po" (jako root). Utwardza rozruch w dwóch etapach:
#
#   etap1  systemd-boot z "editor no", UKI z wbudowaną cmdline, wpisy typu #1
#          odsunięte, własne klucze Secure Boot (sbctl), podpisy. Potem restart.
#   etap2  po restarcie z włączonym Secure Boot: klucz TPM2 związany z PCR 7+12
#          i z PIN-em.
#
# Dlaczego dwa etapy: wgranie kluczy zmienia PCR 7. Klucz TPM zapieczętowany
# przed restartem nie odblokowałby dysku po nim.
#
# Użycie:
#   po-konfiguracja.sh etap1
#   po-konfiguracja.sh etap2 /dev/URZĄDZENIE_LUKS
#
# Zmienne: KERNEL, INITRD (wykrywane dla bieżącego jądra), BH_UKI_NAME.
# Założenia: ESP zamontowana (bootctl --print-esp-path), NVRAM w setup mode
# (tak tworzy ją host/10-utworz-vm.sh), root na LUKS z wpisem w /etc/crypttab.
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/guest/lib-guest.sh"

# Parametry, których nie przenosimy do wbudowanej cmdline.
BH_STRIP_RE='^(BOOT_IMAGE=|initrd=|systemd\.debug_shell|rd\.systemd\.debug_shell|init=|rd\.break|systemd\.break=|systemd\.unit=|systemd\.mask=)'

detect_kernel_initrd() {
  local r; r="$(uname -r)"
  if [[ -z "${KERNEL:-}" ]]; then
    for k in "/boot/vmlinuz-$r" /boot/vmlinuz-linux "/usr/lib/modules/$r/vmlinuz"; do
      [[ -r "$k" ]] && { KERNEL="$k"; break; }
    done
  fi
  if [[ -z "${INITRD:-}" ]]; then
    for i in "/boot/initramfs-$r.img" /boot/initramfs-linux.img "/boot/initrd.img-$r"; do
      [[ -r "$i" ]] && { INITRD="$i"; break; }
    done
  fi
  [[ -n "${KERNEL:-}" ]] || bh_die "nie znaleziono jądra; ustaw KERNEL"
  [[ -n "${INITRD:-}" ]] || bh_die "nie znaleziono initrd; ustaw INITRD"
}

safe_cmdline() {
  local w out=()
  # shellcheck disable=SC2013
  for w in $(cat /proc/cmdline); do
    [[ "$w" =~ $BH_STRIP_RE ]] && continue
    [[ "$w" == console=ttyS* ]] && continue
    out+=("$w")
  done
  printf '%s\n' "${out[*]}"
}

etap1() {
  bh_need bootctl ukify sbctl cryptsetup
  local esp uki name cmdline f
  esp="$(bootctl --print-esp-path)" || bh_die "nie znaleziono ESP"
  name="${BH_UKI_NAME:-boothound-demo}"
  uki="$esp/EFI/Linux/$name.efi"
  detect_kernel_initrd

  sbctl status | grep -qi 'setup mode:.*enabled' \
    || bh_die "firmware nie jest w setup mode; wyczyść klucze w UEFI albo odtwórz NVRAM (host/10-utworz-vm.sh)"

  # systemd-boot zamiast GRUB.
  if ! bootctl is-installed >/dev/null 2>&1; then
    bh_guard "Instalacja systemd-boot na ESP ($esp)" bootctl install
  fi

  # Edytor menu wyłączony. Brak linii "editor" = edytor włączony.
  bh_backup "$esp/loader/loader.conf"
  bh_guard "Zapis $esp/loader/loader.conf z editor no" \
    bash -c 'mkdir -p "$(dirname "$1")" && printf "timeout 3\neditor no\n" > "$1"' _ "$esp/loader/loader.conf"

  # cmdline wbudowywana w UKI, bez groźnych parametrów i bez debug shella na ttyS*.
  cmdline="$(safe_cmdline)"
  bh_info "Wbudowana cmdline: $cmdline"
  bh_backup /etc/kernel/cmdline
  bh_guard "Zapis /etc/kernel/cmdline" \
    bash -c 'mkdir -p /etc/kernel && printf "%s\n" "$1" > /etc/kernel/cmdline' _ "$cmdline"

  # initrd musi umieć odblokować LUKS przez TPM2 w etapie 2.
  root_luks="$(bh_root_luks_dev || true)"
  if [[ -n "$root_luks" ]]; then
    bh_crypttab_tpm "$root_luks"
    bh_initrd_regenerate
  else
    bh_warn "nie wykryto LUKS pod rootem; ścieżka 5 zostanie otwarta"
  fi

  bh_guard "Budowa UKI $uki (jądro $KERNEL, initrd $INITRD, cmdline wbudowana)" \
    ukify build --linux="$KERNEL" --initrd="$INITRD" \
      --cmdline=@/etc/kernel/cmdline --os-release=@/etc/os-release \
      --output="$uki"

  # Wpisy typu #1 z osobnym jądrem omijają wbudowaną cmdline. Odsuwamy je.
  for f in "$esp"/loader/entries/*.conf; do
    [[ -e "$f" ]] || continue
    bh_guard "Odsunięcie wpisu $f (typ #1, cmdline z pliku)" \
      mv -- "$f" "$f.wylaczony"
  done

  # Własne klucze Secure Boot. -m dokłada klucze Microsoftu, żeby nie zablokować
  # option ROM-ów na prawdziwym sprzęcie; w VM nie szkodzi.
  [[ -e /var/lib/sbctl/keys/PK/PK.key || -e /usr/share/secureboot/keys/PK/PK.key ]] \
    || bh_guard "Utworzenie własnych kluczy Secure Boot (sbctl create-keys)" sbctl create-keys
  bh_guard "Wgranie kluczy do NVRAM UEFI (sbctl enroll-keys -m)" sbctl enroll-keys -m

  for f in "$esp/EFI/systemd/systemd-bootx64.efi" "$esp/EFI/BOOT/BOOTX64.EFI" "$uki"; do
    [[ -e "$f" ]] || continue
    bh_guard "Podpisanie $f" sbctl sign -s "$f"
  done

  bh_info "Etap 1 gotowy. Zrestartuj maszynę; po starcie uruchom: $0 etap2 ${root_luks:-/dev/URZĄDZENIE_LUKS}"
  bh_info "Po aktualizacji jądra trzeba przebudować i podpisać UKI (w produkcji robi to kernel-install z layout=uki)."
}

etap2() {
  local dev="${1:-}"
  [[ -n "$dev" ]] || dev="$(bh_root_luks_dev || true)"
  [[ -n "$dev" ]] || bh_die "podaj urządzenie LUKS: $0 etap2 /dev/..."
  bh_need systemd-cryptenroll bootctl
  bh_is_luks "$dev" || bh_die "$dev nie jest urządzeniem LUKS"
  bootctl status 2>/dev/null | grep -qi 'secure boot: enabled' \
    || bh_die "Secure Boot nie jest włączony; etap 2 ma sens dopiero po restarcie z etapu 1"

  bh_info "PCR 7: stan Secure Boot i klucze. PCR 12: cmdline podana z zewnątrz do systemd-stub."
  bh_info "Przy wbudowanej cmdline i Secure Boot stub ignoruje zewnętrzną, więc PCR 12 jest stały; każda próba podmiany go zmienia."
  bh_guard "Klucz TPM2 dla $dev z PCR 7+12 i PIN-em (podasz hasło LUKS, potem nowy PIN)" \
    systemd-cryptenroll --wipe-slot=tpm2 --tpm2-device=auto --tpm2-pcrs=7+12 --tpm2-with-pin=yes "$dev"

  bh_info "VM \"po\" gotowa. Zrób snapshot (host/30-snapshot.sh zapisz po) i uruchom guest/sprawdz.sh po."
}

# Urządzenie LUKS pod rootem, jeśli root leży na dm-crypt.
bh_root_luks_dev() {
  local src
  src="$(findmnt -no SOURCE /)" || return 1
  # -s odwraca drzewo: od roota w dół przez LVM i dm-crypt do partycji.
  lsblk -nspo NAME,FSTYPE "$src" | awk '$2 == "crypto_LUKS" { sub(/^[^\/]*/, "", $1); print $1; exit }' | grep .
}

bh_require_root
case "${1:-}" in
  etap1) etap1 ;;
  etap2) etap2 "${2:-}" ;;
  *) bh_die "użycie: $0 etap1 | etap2 [/dev/URZĄDZENIE_LUKS]" ;;
esac
