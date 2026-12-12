#!/usr/bin/env bash
# Sprawdza, czy host ma wszystko do demo na QEMU. Tylko czyta.
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/lib/vm.sh"

ok=1
check() {
  if command -v "$1" >/dev/null 2>&1; then
    printf '  [ok]    %s\n' "$1"
  elif [[ "${3:-}" == opcjonalne ]]; then
    printf '  [uwaga] %s  (%s)\n' "$1" "$2"
  else
    printf '  [brak]  %s  (%s)\n' "$1" "$2"; ok=0
  fi
}

bh_info "Polecenia"
check qemu-system-x86_64 "pakiet qemu-system-x86"
check qemu-img           "pakiet qemu-utils"
check swtpm              "pakiet swtpm"
check socat              "wysyłanie Ctrl+Alt+F9 do maszyny; bez niego nc -U" opcjonalne
check qemu-nbd           "tryb --root na obrazie, ścieżka 6" opcjonalne

bh_info "Firmware"
if (bh_detect_ovmf) 2>/dev/null; then
  bh_detect_ovmf
  printf '  [ok]    OVMF_CODE=%s\n  [ok]    OVMF_VARS_TEMPLATE=%s\n' "$OVMF_CODE" "$OVMF_VARS_TEMPLATE"
else
  printf '  [brak]  OVMF z Secure Boot (pakiet ovmf / edk2-ovmf)\n'; ok=0
fi

bh_info "KVM"
if [[ -w /dev/kvm ]]; then
  printf '  [ok]    /dev/kvm\n'
else
  printf '  [uwaga] brak zapisu do /dev/kvm: maszyny ruszą, ale bardzo wolno (dodaj się do grupy kvm)\n'
fi

bh_info "sec_lab_guard"
if [[ -r "$SEC_LAB_GUARD_LIB" ]]; then
  printf '  [ok]    %s\n' "$SEC_LAB_GUARD_LIB"
else
  printf '  [brak]  %s  (ustaw SEC_LAB_GUARD_LIB w demo/demo.conf)\n' "$SEC_LAB_GUARD_LIB"; ok=0
fi

if [[ $ok == 1 ]]; then bh_info "Host gotowy."; else bh_warn "Uzupełnij braki powyżej."; exit 1; fi
