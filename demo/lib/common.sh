# shellcheck shell=bash
# Wspólne funkcje skryptów demo BootHound. Ładowane przez `source`, nie uruchamiane.
#
# Każdy krok, który coś zmienia (dysk, NVRAM, TPM, konfiguracja rozruchu),
# idzie przez bh_guard -> sec_lab_guard z zajęć. Skrypty nie mają własnej
# implementacji strażnika: jeśli biblioteki nie ma, krok destrukcyjny się nie wykona.

set -euo pipefail

BH_DEMO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# Opcjonalny plik z ustawieniami lokalnymi (nie w repo).
if [[ -f "$BH_DEMO_DIR/demo.conf" ]]; then
  # shellcheck source=/dev/null
  source "$BH_DEMO_DIR/demo.conf"
fi

# Ścieżka do biblioteki z funkcją sec_lab_guard (z zajęć). Nadpisz w demo.conf
# albo zmienną środowiskową.
: "${SEC_LAB_GUARD_LIB:=$HOME/sec_lab/sec_lab_guard.sh}"
# 1 = tylko wypisz, co by się stało; nic nie wykonuj.
: "${BH_DRY_RUN:=0}"
# Katalog na dyski, NVRAM i stan TPM maszyn demo.
: "${BH_VM_DIR:=$HOME/boothound-vm}"
# Binarka audytora (w gościu albo na hoście przy --root).
: "${BOOTHOUND_BIN:=boothound}"

bh_info()  { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
bh_warn()  { printf '\033[1;33m!!\033[0m %s\n' "$*" >&2; }
bh_die()   { printf '\033[1;31mBŁĄD:\033[0m %s\n' "$*" >&2; exit 2; }

# Wypisuje polecenie w postaci gotowej do wklejenia.
bh_quote() { local out; printf -v out '%q ' "$@"; printf '%s\n' "${out% }"; }

bh_need() {
  local cmd
  for cmd in "$@"; do
    command -v "$cmd" >/dev/null 2>&1 || bh_die "brak polecenia: $cmd"
  done
}

bh_load_guard() {
  if declare -F sec_lab_guard >/dev/null; then
    return 0
  fi
  if [[ ! -r "$SEC_LAB_GUARD_LIB" ]]; then
    bh_die "nie znaleziono sec_lab_guard w $SEC_LAB_GUARD_LIB (ustaw SEC_LAB_GUARD_LIB). Kroki destrukcyjne nie wykonają się bez strażnika."
  fi
  # shellcheck source=/dev/null
  source "$SEC_LAB_GUARD_LIB"
  declare -F sec_lab_guard >/dev/null \
    || bh_die "$SEC_LAB_GUARD_LIB nie definiuje funkcji sec_lab_guard"
}

# bh_guard "OPIS" POLECENIE [ARG...]
#
# Jedyne miejsce, które woła sec_lab_guard. Założony interfejs (opisany w
# demo/README.md): sec_lab_guard OPIS POLECENIE [ARG...] pokazuje opis,
# prosi o potwierdzenie, wykonuje polecenie i zwraca jego kod; odmowa daje
# kod różny od zera. Jeśli prawdziwy interfejs jest inny, popraw tylko tę funkcję.
bh_guard() {
  local opis="$1"; shift
  if [[ "$BH_DRY_RUN" == 1 ]]; then
    printf '[dry-run] %s\n          %s\n' "$opis" "$(bh_quote "$@")"
    return 0
  fi
  bh_load_guard
  sec_lab_guard "$opis" "$@"
}

# Kroki tylko do odczytu: wykonywane bez strażnika, ale widoczne w logu.
bh_run() {
  printf '\033[2m$ %s\033[0m\n' "$(bh_quote "$@")"
  if [[ "$BH_DRY_RUN" == 1 ]]; then return 0; fi
  "$@"
}

bh_require_root() {
  [[ "$BH_DRY_RUN" == 1 || $EUID -eq 0 ]] || bh_die "ten skrypt trzeba uruchomić jako root (sudo), bo zmienia konfigurację rozruchu"
}

bh_vm_name_ok() {
  case "${1:-}" in
    przed|po) ;;
    *) bh_die "nazwa maszyny musi być: przed albo po" ;;
  esac
}
