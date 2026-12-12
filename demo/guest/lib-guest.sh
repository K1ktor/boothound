# shellcheck shell=bash disable=SC2034
# Pomocnicze funkcje dla skryptów uruchamianych w gościu. Ładowane po common.sh.

# Plik z hasłem GRUB tworzony przez ustaw-haslo-grub.sh.
BH_GRUB_PASSWORD_SNIPPET=/etc/grub.d/01_boothound_password
BH_BACKUP_DIR="${BH_BACKUP_DIR:-/root/boothound-backup}"

# Kopia pliku przed zmianą. Zawsze wolno zrobić, więc bez strażnika.
bh_backup() {
  local f="$1"
  [[ -e "$f" ]] || return 0
  bh_run mkdir -p "$BH_BACKUP_DIR"
  bh_run cp -a -- "$f" "$BH_BACKUP_DIR/$(basename "$f").$(date +%Y%m%d-%H%M%S)"
}

# bh_set_kv PLIK KLUCZ WARTOŚĆ: ustawia KLUCZ=WARTOŚĆ w pliku w stylu /etc/default/grub.
bh_set_kv() {
  local file="$1" key="$2" value="$3"
  if grep -qE "^#?[[:space:]]*${key}=" "$file"; then
    bh_guard "Ustawienie $key=$value w $file" \
      sed -i -E "s|^#?[[:space:]]*${key}=.*|${key}=${value}|" "$file"
  else
    bh_guard "Dopisanie $key=$value do $file" \
      bash -c 'printf "%s=%s\n" "$2" "$3" >> "$1"' _ "$file" "$key" "$value"
  fi
}

bh_grub_regenerate() {
  local cfg
  if command -v update-grub >/dev/null 2>&1; then
    bh_guard "Wygenerowanie grub.cfg (update-grub)" update-grub
  elif command -v grub2-mkconfig >/dev/null 2>&1; then
    cfg=/boot/grub2/grub.cfg
    bh_guard "Wygenerowanie $cfg" grub2-mkconfig -o "$cfg"
  elif command -v grub-mkconfig >/dev/null 2>&1; then
    cfg=/boot/grub/grub.cfg
    bh_guard "Wygenerowanie $cfg" grub-mkconfig -o "$cfg"
  else
    bh_die "nie znaleziono update-grub / grub-mkconfig / grub2-mkconfig"
  fi
}

bh_initrd_regenerate() {
  if command -v dracut >/dev/null 2>&1; then
    bh_guard "Przebudowa initrd (dracut)" dracut --force --regenerate-all
  elif command -v mkinitcpio >/dev/null 2>&1; then
    bh_guard "Przebudowa initrd (mkinitcpio)" mkinitcpio -P
  elif command -v update-initramfs >/dev/null 2>&1; then
    bh_warn "initramfs-tools nie obsługuje tpm2-device=; zainstaluj dracut, inaczej TPM nie odblokuje dysku"
    bh_guard "Przebudowa initrd (update-initramfs)" update-initramfs -u -k all
  else
    bh_die "nie znaleziono dracut / mkinitcpio / update-initramfs"
  fi
}

bh_is_luks() { cryptsetup isLuks "$1" 2>/dev/null; }

# Dopisuje tpm2-device=auto do opcji wpisu w /etc/crypttab dla danego urządzenia.
bh_crypttab_tpm() {
  local dev="$1" uuid
  uuid="$(blkid -o value -s UUID "$dev")"
  [[ -f /etc/crypttab ]] || bh_die "brak /etc/crypttab"
  if grep -E "UUID=${uuid}|${dev}" /etc/crypttab | grep -q 'tpm2-device='; then
    bh_info "crypttab ma już tpm2-device= dla $dev"
    return 0
  fi
  grep -qE "UUID=${uuid}|${dev}" /etc/crypttab \
    || bh_die "brak wpisu dla $dev (UUID=$uuid) w /etc/crypttab"
  bh_backup /etc/crypttab
  # Czwarta kolumna to opcje; gdy jej nie ma, dopisujemy ją.
  bh_guard "Dopisanie tpm2-device=auto do wpisu $dev w /etc/crypttab" \
    bash -c '
      tmp="$(mktemp /etc/crypttab.XXXXXX)"
      awk -v u="$1" -v d="$2" "
        !/^[[:space:]]*#/ && (\$2 == u || \$2 == d) {
          if (NF >= 4) { \$4 = \$4 \",tpm2-device=auto\" }
          else { if (NF == 2) \$3 = \"none\"; \$4 = \"tpm2-device=auto\" }
        }
        { print }" /etc/crypttab > "$tmp"
      chmod --reference=/etc/crypttab "$tmp"
      mv -- "$tmp" /etc/crypttab' _ "UUID=${uuid}" "$dev"
}
