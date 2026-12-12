#!/usr/bin/env bash
# Uruchamiane W GOŚCIU "przed" (jako root). Ustawia słaby, ale typowy rozruch:
#   - menu GRUB widoczne (GRUB_TIMEOUT_STYLE=menu), bez hasła GRUB,
#   - opcjonalnie: LUKS odblokowywany przez TPM związany tylko z PCR 7
#     ("mam szyfrowanie, a i tak przegrywam").
#
# Użycie: przed-konfiguracja.sh [--tpm-pcr7 /dev/URZĄDZENIE_LUKS]
#
# Wariant z TPM wymaga initrd z systemd-cryptsetup (dracut albo mkinitcpio
# z hookiem sd-encrypt). Debianowy initramfs-tools nie odblokowuje przez TPM2.
source "$(dirname "${BASH_SOURCE[0]}")/../lib/common.sh"
source "$BH_DEMO_DIR/guest/lib-guest.sh"

luks_dev=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --tpm-pcr7) luks_dev="${2:?brak urządzenia po --tpm-pcr7}"; shift 2 ;;
    *) bh_die "nieznana opcja: $1" ;;
  esac
done
bh_require_root

# 1. Menu GRUB widoczne przy starcie, żeby na zajęciach nie polować na Esc/Shift.
bh_backup /etc/default/grub
bh_set_kv /etc/default/grub GRUB_TIMEOUT_STYLE menu
bh_set_kv /etc/default/grub GRUB_TIMEOUT 10

# 2. Bez hasła GRUB (gdyby zostało z wcześniejszej próby demo).
if [[ -e "$BH_GRUB_PASSWORD_SNIPPET" ]]; then
  bh_guard "Usunięcie hasła GRUB ($BH_GRUB_PASSWORD_SNIPPET)" rm -f -- "$BH_GRUB_PASSWORD_SNIPPET"
fi
bh_grub_regenerate

# 3. Wariant mocniejszy: TPM tylko z PCR 7.
if [[ -n "$luks_dev" ]]; then
  bh_need systemd-cryptenroll
  bh_is_luks "$luks_dev" || bh_die "$luks_dev nie jest urządzeniem LUKS"
  bh_info "PCR 7 mierzy tylko stan Secure Boot. Zmiana cmdline w GRUB go nie zmienia, więc dysk odblokuje się sam także po ataku."
  bh_guard "Dodanie do $luks_dev klucza TPM2 związanego tylko z PCR 7, bez PIN-u (podasz obecne hasło LUKS)" \
    systemd-cryptenroll --wipe-slot=tpm2 --tpm2-device=auto --tpm2-pcrs=7 "$luks_dev"
  bh_crypttab_tpm "$luks_dev"
  bh_initrd_regenerate
fi

bh_info "VM \"przed\" gotowa. Zrób snapshot (host/30-snapshot.sh zapisz przed) i uruchom guest/sprawdz.sh przed."
