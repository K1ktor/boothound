#!/usr/bin/env bash
# Krok 4 demo, W GOŚCIU "przed" (jako root): ustawia hasło GRUB na żywo.
# Edycja wpisu w menu (klawisz e) wymaga potem loginu i hasła, więc ścieżka 2
# się zamyka. Ścieżka 5 zostaje otwarta: dysk z innego nośnika dalej jest do wzięcia.
#
# Użycie: ustaw-haslo-grub.sh [UŻYTKOWNIK]   (domyślnie admin)
#
# Uwaga: GRUB z superusers wymaga hasła także do zwykłego rozruchu wpisów bez
# --unrestricted. Fedora dodaje --unrestricted sama, Debian nie: tam po tym
# kroku każdy start zapyta o hasło. Na demo to nie przeszkadza.
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/guest/lib-guest.sh"

user="${1:-admin}"
[[ "$user" =~ ^[A-Za-z0-9_]+$ ]] || bh_die "niepoprawna nazwa użytkownika GRUB: $user"
bh_require_root

mkpasswd=""
for c in grub-mkpasswd-pbkdf2 grub2-mkpasswd-pbkdf2; do
  command -v "$c" >/dev/null 2>&1 && { mkpasswd="$c"; break; }
done
[[ -n "$mkpasswd" ]] || bh_die "brak grub-mkpasswd-pbkdf2"

bh_info "Podaj nowe hasło GRUB dwa razy."
hash="$("$mkpasswd" | sed -n 's/.*is \(grub\.pbkdf2\.[^[:space:]]*\).*/\1/p')"
[[ "$hash" == grub.pbkdf2.* ]] || bh_die "nie udało się odczytać skrótu hasła"

content="#!/bin/sh
# Wygenerowane przez boothound/demo/guest/ustaw-haslo-grub.sh
cat <<'EOF'
set superusers=\"$user\"
password_pbkdf2 $user $hash
EOF
"
bh_guard "Zapis hasła GRUB dla $user w $BH_GRUB_PASSWORD_SNIPPET" \
  bash -c 'umask 077; printf "%s" "$2" > "$1" && chmod 0700 "$1"' _ "$BH_GRUB_PASSWORD_SNIPPET" "$content"
bh_grub_regenerate

bh_info "Hasło ustawione. Uruchom guest/sprawdz.sh przed-haslo: ścieżka 2 zamknięta, 5 dalej otwarta."
