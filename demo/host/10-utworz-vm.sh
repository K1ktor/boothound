#!/usr/bin/env bash
# Tworzy pustą maszynę "przed" albo "po": dysk qcow2, własna kopia NVRAM UEFI
# (bez kluczy Secure Boot) i katalog na stan wirtualnego TPM.
#
# Użycie: 10-utworz-vm.sh przed|po [ROZMIAR_DYSKU]   (domyślnie 20G)
# Potem: 20-uruchom-vm.sh NAZWA --iso PLIK.iso i zwykła instalacja systemu.
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/lib/vm.sh"

[[ $# -ge 1 ]] || bh_die "użycie: $0 przed|po [ROZMIAR_DYSKU]"
bh_vm_paths "$1"
size="${2:-20G}"
bh_need qemu-img
bh_detect_ovmf

if [[ -e "$VM_DISK" ]]; then
  bh_warn "$VM_DISK już istnieje."
  bh_guard "Usunięcie istniejącej maszyny $VM_NAME ($VM_DIR) przed utworzeniem nowej" \
    rm -rf -- "$VM_DIR"
fi

bh_run mkdir -p "$VM_DIR" "$VM_TPM_DIR" "$VM_SNAP_DIR"
bh_guard "Utworzenie dysku $VM_DISK ($size)" \
  qemu-img create -f qcow2 "$VM_DISK" "$size"
bh_guard "Skopiowanie pustego NVRAM UEFI (bez kluczy Secure Boot) do $VM_VARS" \
  cp -- "$OVMF_VARS_TEMPLATE" "$VM_VARS"

bh_info "Maszyna $VM_NAME gotowa w $VM_DIR."
case "$VM_NAME" in
  przed) bh_info "Zainstaluj system z GRUB-em. Wariant podstawowy: bez szyfrowania. Wariant mocniejszy: LUKS (potem guest/przed-konfiguracja.sh --tpm-pcr7)." ;;
  po)    bh_info "Zainstaluj system z LUKS na root. Potem w gościu guest/po-konfiguracja.sh etap1, restart, etap2." ;;
esac
