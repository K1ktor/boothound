#!/usr/bin/env bash
# Ścieżka 6 (złoty obraz): audyt obrazu dysku bez uruchamiania maszyny.
# Podłącza qcow2 przez qemu-nbd TYLKO DO ODCZYTU, montuje root (i ESP) z -o ro
# i uruchamia `boothound --root`. Na koniec wszystko odłącza.
#
# Użycie (jako root): 40-zloty-obraz.sh przed|po [ARGUMENTY_BOOTHOUND...]
# Partycje: BH_ROOT_PART (domyślnie 2) i BH_ESP_PART (domyślnie 1).
# Root zaszyfrowany LUKS-em nie da się tak zamontować: wtedy to demo robi się na
# nieszyfrowanej VM "przed" albo na szablonie obrazu, a nie na VM "po".
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/lib/vm.sh"

[[ $# -ge 1 ]] || bh_die "użycie: $0 przed|po [ARGUMENTY_BOOTHOUND...]"
bh_vm_paths "$1"; shift
bh_require_root
bh_need qemu-nbd mount umount
[[ -f "$VM_DISK" ]] || bh_die "brak $VM_DISK"
bh_vm_running && bh_die "wyłącz najpierw maszynę $VM_NAME"

nbd="${BH_NBD_DEV:-/dev/nbd0}"
root_part="${nbd}p${BH_ROOT_PART:-2}"
esp_part="${nbd}p${BH_ESP_PART:-1}"
mnt="$(mktemp -d /tmp/boothound-root.XXXXXX)"

# shellcheck disable=SC2329  # wołane przez trap
cleanup() {
  mountpoint -q "$mnt/boot/efi" 2>/dev/null && umount "$mnt/boot/efi"
  mountpoint -q "$mnt/efi" 2>/dev/null && umount "$mnt/efi"
  mountpoint -q "$mnt" && umount "$mnt"
  qemu-nbd --disconnect "$nbd" >/dev/null 2>&1 || true
  rmdir "$mnt" 2>/dev/null || true
}
trap cleanup EXIT

bh_run modprobe nbd max_part=8
bh_guard "Podłączenie $VM_DISK jako $nbd (tylko do odczytu)" \
  qemu-nbd --read-only --connect="$nbd" "$VM_DISK"
bh_run udevadm settle
if [[ "$(blkid -o value -s TYPE "$root_part" 2>/dev/null || true)" == crypto_LUKS ]]; then
  bh_die "$root_part to LUKS; audyt obrazu robi się na nieszyfrowanym szablonie"
fi
bh_guard "Montowanie $root_part w $mnt tylko do odczytu" \
  mount -o ro,noexec,nodev,nosuid "$root_part" "$mnt"
for esp_dir in boot/efi efi; do
  if [[ -d "$mnt/$esp_dir" ]] && [[ -b "$esp_part" ]]; then
    bh_guard "Montowanie ESP $esp_part w $mnt/$esp_dir tylko do odczytu" \
      mount -o ro,noexec,nodev,nosuid "$esp_part" "$mnt/$esp_dir"
    break
  fi
done

bh_info "Audyt obrazu $VM_NAME"
set +e
bh_run "$BOOTHOUND_BIN" --root "$mnt" "$@"
code=$?
set -e
bh_info "boothound zakończył się kodem $code"
exit "$code"
