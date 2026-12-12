#!/usr/bin/env bash
# Uruchamia maszynę demo w QEMU: UEFI (OVMF z obsługą Secure Boot), TPM 2.0
# przez swtpm, monitor QEMU na gnieździe (do wysłania Ctrl+Alt+F9) i konsola
# szeregowa na gnieździe (do ścieżki 3).
#
# Użycie: 20-uruchom-vm.sh przed|po [--iso PLIK.iso]
#
# Uruchomienie nic nie zmienia poza stanem samej maszyny, więc nie idzie
# przez strażnika. swtpm żyje tylko tyle, co QEMU (--terminate).
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/lib/vm.sh"

[[ $# -ge 1 ]] || bh_die "użycie: $0 przed|po [--iso PLIK.iso]"
bh_vm_paths "$1"; shift
iso=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --iso) iso="${2:?brak pliku po --iso}"; shift 2 ;;
    *) bh_die "nieznana opcja: $1" ;;
  esac
done

bh_need qemu-system-x86_64 swtpm
bh_detect_ovmf
[[ -f "$VM_DISK" ]] || bh_die "brak $VM_DISK; najpierw host/10-utworz-vm.sh $VM_NAME"
bh_vm_running && bh_die "maszyna $VM_NAME już działa"

rm -f -- "$VM_TPM_SOCK" "$VM_MONITOR" "$VM_SERIAL"

bh_info "Start swtpm (TPM 2.0, stan w $VM_TPM_DIR)"
swtpm socket --tpm2 \
  --tpmstate "dir=$VM_TPM_DIR" \
  --ctrl "type=unixio,path=$VM_TPM_SOCK" \
  --terminate &
swtpm_pid=$!
trap 'kill "$swtpm_pid" 2>/dev/null || true' EXIT
for _ in $(seq 50); do [[ -S "$VM_TPM_SOCK" ]] && break; sleep 0.1; done
[[ -S "$VM_TPM_SOCK" ]] || bh_die "swtpm nie wystartował"

accel=(-accel tcg)
[[ -w /dev/kvm ]] && accel=(-accel kvm -cpu host)

# shellcheck disable=SC2054  # przecinki należą do opcji QEMU
args=(
  -name "boothound-$VM_NAME"
  -machine q35,smm=on
  "${accel[@]}"
  -m "${BH_VM_RAM:-2048}" -smp "${BH_VM_CPUS:-2}"
  # Secure Boot w OVMF wymaga SMM i zabezpieczonego pflash.
  -global driver=cfi.pflash01,property=secure,value=on
  -drive "if=pflash,format=raw,unit=0,readonly=on,file=$OVMF_CODE"
  -drive "if=pflash,format=raw,unit=1,file=$VM_VARS"
  -chardev "socket,id=chrtpm,path=$VM_TPM_SOCK"
  -tpmdev emulator,id=tpm0,chardev=chrtpm
  -device tpm-tis,tpmdev=tpm0
  -drive "file=$VM_DISK,if=virtio,format=qcow2"
  -nic user,model=virtio-net-pci
  -monitor "unix:$VM_MONITOR,server,nowait"
  -serial "unix:$VM_SERIAL,server,nowait"
)
# Bez okna (np. przez SSH): BH_QEMU_DISPLAY=none, a obraz przez VNC: BH_QEMU_DISPLAY=vnc=:1
[[ -n "${BH_QEMU_DISPLAY:-}" ]] && args+=(-display "$BH_QEMU_DISPLAY")
if [[ -n "$iso" ]]; then
  [[ -r "$iso" ]] || bh_die "nie można czytać $iso"
  args+=(-cdrom "$iso" -boot once=d)
fi

bh_info "Ctrl+Alt+F9 do gościa: host/klawisz.sh $VM_NAME ctrl-alt-f9"
bh_info "Konsola szeregowa: socat - UNIX-CONNECT:$VM_SERIAL"
bh_run qemu-system-x86_64 "${args[@]}"
