#!/usr/bin/env bash
# Wysyła skrót klawiszowy do działającej maszyny przez monitor QEMU.
# Okno QEMU (GTK/SDL) przechwytuje Ctrl+Alt, więc Ctrl+Alt+F9 z klawiatury
# zwykle do gościa nie dociera.
#
# Użycie: klawisz.sh przed|po [KLAWISZ]   (domyślnie ctrl-alt-f9)
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/lib/vm.sh"

[[ $# -ge 1 ]] || bh_die "użycie: $0 przed|po [KLAWISZ]"
bh_vm_paths "$1"
key="${2:-ctrl-alt-f9}"
[[ "$key" =~ ^[a-z0-9_-]+$ ]] || bh_die "niepoprawna nazwa klawisza: $key"
bh_vm_running || bh_die "maszyna $VM_NAME nie działa (brak $VM_MONITOR)"
bh_monitor_cmd "sendkey $key" >/dev/null
bh_info "Wysłano $key do $VM_NAME"
