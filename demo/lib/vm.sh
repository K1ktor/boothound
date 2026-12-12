# shellcheck shell=bash disable=SC2034
# Ścieżki i wykrywanie firmware dla maszyn QEMU demo. Ładowane po common.sh.

# Pliki OVMF różnią się między dystrybucjami. Pierwszy istniejący wygrywa;
# nadpisz OVMF_CODE / OVMF_VARS_TEMPLATE w demo.conf, jeśli trzeba.
bh_detect_ovmf() {
  local c v
  if [[ -z "${OVMF_CODE:-}" ]]; then
    for c in \
      /usr/share/OVMF/OVMF_CODE_4M.secboot.fd \
      /usr/share/edk2/ovmf/OVMF_CODE.secboot.fd \
      /usr/share/edk2/x64/OVMF_CODE.secboot.4m.fd \
      /usr/share/OVMF/OVMF_CODE.secboot.fd; do
      [[ -r "$c" ]] && { OVMF_CODE="$c"; break; }
    done
  fi
  if [[ -z "${OVMF_VARS_TEMPLATE:-}" ]]; then
    # Szablon BEZ wgranych kluczy: Secure Boot wyłączony, firmware w setup mode.
    # VM "przed" tak zostaje, VM "po" dostaje własne klucze przez sbctl.
    for v in \
      /usr/share/OVMF/OVMF_VARS_4M.fd \
      /usr/share/edk2/ovmf/OVMF_VARS.fd \
      /usr/share/edk2/x64/OVMF_VARS.4m.fd \
      /usr/share/OVMF/OVMF_VARS.fd; do
      [[ -r "$v" ]] && { OVMF_VARS_TEMPLATE="$v"; break; }
    done
  fi
  [[ -n "${OVMF_CODE:-}" ]] || bh_die "nie znaleziono OVMF_CODE z Secure Boot (pakiet ovmf / edk2-ovmf); ustaw OVMF_CODE"
  [[ -n "${OVMF_VARS_TEMPLATE:-}" ]] || bh_die "nie znaleziono szablonu OVMF_VARS; ustaw OVMF_VARS_TEMPLATE"
}

# Ustawia zmienne VM_* dla maszyny "przed" albo "po".
bh_vm_paths() {
  local name="$1"
  bh_vm_name_ok "$name"
  VM_NAME="$name"
  VM_DIR="$BH_VM_DIR/$name"
  VM_DISK="$VM_DIR/dysk.qcow2"
  VM_VARS="$VM_DIR/OVMF_VARS.fd"
  VM_TPM_DIR="$VM_DIR/tpm"
  VM_TPM_SOCK="$VM_DIR/swtpm.sock"
  VM_MONITOR="$VM_DIR/monitor.sock"
  VM_SERIAL="$VM_DIR/serial.sock"
  VM_SNAP_DIR="$VM_DIR/snapshoty"
}

bh_vm_running() {
  [[ -S "$VM_MONITOR" ]] && bh_monitor_cmd info status >/dev/null 2>&1
}

# Wysyła jedno polecenie do monitora QEMU (socat albo nc -U).
bh_monitor_cmd() {
  [[ -S "$VM_MONITOR" ]] || return 1
  if command -v socat >/dev/null 2>&1; then
    printf '%s\n' "$*" | socat - "UNIX-CONNECT:$VM_MONITOR"
  else
    printf '%s\n' "$*" | nc -U -q1 "$VM_MONITOR"
  fi
}
