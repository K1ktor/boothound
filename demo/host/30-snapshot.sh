#!/usr/bin/env bash
# Snapshot całej maszyny demo: dysk (wewnętrzny snapshot qcow2), NVRAM UEFI
# i stan TPM. Same dyski nie wystarczą: klucze Secure Boot siedzą w NVRAM,
# a zapieczętowany klucz LUKS i PCR-y w stanie swtpm.
#
# Użycie: 30-snapshot.sh zapisz|przywroc|lista przed|po [NAZWA]  (domyślnie "czysta")
# Maszyna musi być wyłączona.
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/lib/vm.sh"

[[ $# -ge 2 ]] || bh_die "użycie: $0 zapisz|przywroc|lista przed|po [NAZWA]"
action="$1"
bh_vm_paths "$2"
snap="${3:-czysta}"
[[ "$snap" =~ ^[A-Za-z0-9_.-]+$ ]] || bh_die "niepoprawna nazwa snapshotu: $snap"
bh_need qemu-img
[[ -f "$VM_DISK" ]] || bh_die "brak $VM_DISK"
bh_vm_running && bh_die "wyłącz najpierw maszynę $VM_NAME"

dir="$VM_SNAP_DIR/$snap"
case "$action" in
  lista)
    bh_run qemu-img snapshot -l "$VM_DISK"
    bh_run ls -1 "$VM_SNAP_DIR"
    ;;
  zapisz)
    if qemu-img snapshot -l "$VM_DISK" | awk 'NR>2 {print $2}' | grep -qx -- "$snap"; then
      bh_guard "Nadpisanie snapshotu dysku $snap maszyny $VM_NAME" \
        qemu-img snapshot -d "$snap" "$VM_DISK"
    fi
    if [[ -e "$dir" ]]; then
      bh_guard "Nadpisanie zapisanego NVRAM i stanu TPM snapshotu $snap ($dir)" \
        rm -rf -- "$dir"
    fi
    bh_run qemu-img snapshot -c "$snap" "$VM_DISK"
    bh_run mkdir -p "$dir"
    bh_run cp -- "$VM_VARS" "$dir/OVMF_VARS.fd"
    bh_run cp -a -- "$VM_TPM_DIR" "$dir/tpm"
    bh_info "Zapisano snapshot $snap maszyny $VM_NAME"
    ;;
  przywroc)
    [[ -d "$dir" ]] || bh_die "brak snapshotu $snap ($dir)"
    bh_guard "Przywrócenie dysku $VM_NAME do snapshotu $snap (zmiany od snapshotu przepadną)" \
      qemu-img snapshot -a "$snap" "$VM_DISK"
    bh_guard "Przywrócenie NVRAM UEFI $VM_NAME ze snapshotu $snap" \
      cp -- "$dir/OVMF_VARS.fd" "$VM_VARS"
    bh_guard "Przywrócenie stanu TPM $VM_NAME ze snapshotu $snap" \
      bash -c 'rm -rf -- "$1" && cp -a -- "$2" "$1"' _ "$VM_TPM_DIR" "$dir/tpm"
    bh_info "Maszyna $VM_NAME przywrócona do $snap"
    ;;
  *) bh_die "nieznana akcja: $action (zapisz|przywroc|lista)" ;;
esac
