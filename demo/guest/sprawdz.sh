#!/usr/bin/env bash
# Uruchamia boothound w gościu, zapisuje raport JSON i porównuje kod wyjścia
# z tym, czego oczekuje scenariusz. Tylko czyta; nie wymaga roota (bez roota
# część faktów, np. nagłówek LUKS, wyjdzie jako nieznana, i tak ma być).
#
# Użycie: sprawdz.sh przed|przed-atak|przed-haslo|po [ARGUMENTY_BOOTHOUND...]
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"

stage="${1:-}"; shift || true
case "$stage" in
  przed)       expect=1; note="Oczekiwane: ścieżki 2 (edycja menu) i 5 (dane przy zmienionym rozruchu) otwarte." ;;
  przed-atak)  expect=1; note="Oczekiwane: ścieżka 1 otwarta (systemd.debug_shell w /proc/cmdline). Potem: journalctl -u debug-shell.service" ;;
  przed-haslo) expect=1; note="Oczekiwane: ścieżka 2 zamknięta (hasło GRUB), ścieżka 5 dalej otwarta." ;;
  po)          expect=0; note="Oczekiwane: wszystkie ścieżki zamknięte, kod 0. Hasło firmware zostaje nieznane." ;;
  *) bh_die "użycie: $0 przed|przed-atak|przed-haslo|po [ARGUMENTY_BOOTHOUND...]" ;;
esac
bh_need "$BOOTHOUND_BIN"

out_dir="${BH_RAPORTY:-$HOME/boothound-raporty}"
mkdir -p "$out_dir"
json="$out_dir/$stage-$(date +%Y%m%d-%H%M%S).json"

bh_info "$note"
set +e
"$BOOTHOUND_BIN" "$@"
code=$?
# --json dochodzi w kroku 3 planu; starsza binarka go nie zna.
if "$BOOTHOUND_BIN" --help 2>/dev/null | grep -q -- '--json'; then
  "$BOOTHOUND_BIN" --json "$@" > "$json"
  bh_info "Raport JSON: $json"
else
  bh_warn "ta wersja boothound nie ma --json; zapisuję tylko kod wyjścia"
fi
set -e

if [[ $code -eq $expect ]]; then
  bh_info "Kod wyjścia $code, zgodnie ze scenariuszem."
else
  bh_warn "Kod wyjścia $code, scenariusz oczekuje $expect. Sprawdź raport, zanim pójdziesz dalej."
  exit 1
fi
