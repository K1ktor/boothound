# BootHound: plan projektu na BSI

12 gru 2026 · Wiktor

## W skrócie

BootHound (binarka `boothound`) odpowiada na pytanie z notatki o systemd.debug_shell: czy osoba z dostępem do konsoli albo do linii poleceń jądra może przejąć ten system?

- Zbiera fakty o łańcuchu rozruchu: cmdline, bootloader, Secure Boot, UKI, LUKS z TPM. Tylko czyta, niczego nie zmienia.
- Z faktów wylicza ścieżki ataku i każdej daje stan: otwarta, zamknięta albo nieznana.
- Na zajęciach pokazujesz atak evil maid na żywo: działa na VM „przed”, nie działa na VM „po”.

Trafia w przedmiot, bo notatka sama proponuje zamienić swoją listę kontrolną w audyt (Lynis, OpenSCAP, test w CI obrazów). Zasady działania narzędzia są wzięte z materiałów o cargo-lbin.

## Co sprawdza

Jedenaście faktów, prawie wszystkie z listy kontrolnej w notatce o systemd.debug_shell (rozdz. 3–5). Większość czyta się bez roota.

| Fakt | Skąd | Root? |
|---|---|---|
| Groźne parametry teraz: `systemd.debug_shell`, `rd.systemd.debug_shell`, `init=`, `rd.break`, `systemd.break=`, `systemd.unit=`, `systemd.mask=` | `/proc/cmdline` | nie |
| Te same parametry na stałe | `/etc/default/grub`, `/boot/loader/entries/*.conf`, `/etc/kernel/cmdline` | zwykle nie |
| Debug shell skierowany na konsolę szeregową (`=ttyS*`) | jak wyżej | nie |
| `debug-shell.service`: włączona, działa, zamaskowana | `systemctl is-enabled`, `systemctl is-active` | nie |
| Hasło GRUB (`superusers` + `password_pbkdf2`) | `grub.cfg` | czasem, zależy od uprawnień pliku |
| Edytor systemd-boot (`editor no`; brak linii = włączony) | `loader.conf` na partycji EFI | czasem |
| Secure Boot | `bootctl status`, `sbctl status` albo zmienna EFI SecureBoot | nie |
| UKI z wbudowaną cmdline | `ukify inspect` na pliku .efi | czasem |
| LUKS z TPM2: które PCR-y, czy jest PIN | `cryptsetup luksDump` | tak |
| Czy debug shell był już kiedyś uruchomiony | `journalctl -u debug-shell.service` | grupa systemd-journal albo root |
| Hasło firmware, rozruch z USB | nie da się sprawdzić z systemu | zawsze nieznane |

Każdy fakt ma wartość i źródło albo jest nieznany z podanym powodem, np. „brak uprawnień do nagłówka LUKS”. Tryb `--root KATALOG` czyta te same pliki z zamontowanego obrazu VM lub szablonu.

## Ścieżki ataku

Patrz [model-zagrozen.md](model-zagrozen.md#ścieżki-ataku).

Kod wyjścia: 0 tylko wtedy, gdy wszystkie ścieżki są potwierdzone jako zamknięte; 1, gdy któraś jest otwarta albo nieznana; 2 przy błędnym użyciu.

## Zasady projektu

Patrz [odrzucone-alternatywy.md](odrzucone-alternatywy.md#zasady).

## Technologia

Rdzeń w Ruście, demo w Bashu, testy na VM z UEFI i wirtualnym TPM.

- Rust: clap do CLI, serde i serde_json do JSON-a. Jedna binarka, łatwo wrzucić na VM.
- Bash: skrypty demo. Każdy destrukcyjny krok idzie przez `sec_lab_guard` z zajęć.
- VM: UEFI, Secure Boot i TPM 2.0, np. VirtualBox 7, Hyper-V generacji 2 albo QEMU z OVMF i swtpm.
- Opcjonalnie Godot: czyta JSON z audytu i rysuje łańcuch rozruchu z czerwonymi ogniwami.

## Scenariusz demo

Około 10 minut: atak działa na VM „przed”, nie działa na VM „po”, a audyt za każdym razem mówi dlaczego.

### Przygotowanie

- VM „przed”: GRUB bez hasła, dysk bez szyfrowania. Wersja mocniejsza: LUKS z TPM związanym tylko z PCR 7, czyli „mam szyfrowanie”, a i tak przegrywam.
- VM „po”, gotowa wcześniej: systemd-boot z `editor no`, Secure Boot z własnymi kluczami (sbctl), UKI z wbudowaną cmdline, TPM związany z PCR 7+12 i PIN-em.
- Snapshot obu maszyn.
- Ukryte menu GRUB: ustaw `GRUB_TIMEOUT_STYLE=menu` albo trzymaj Esc lub Shift przy starcie.
- Ctrl+Alt+F9 wysyłasz przez menu maszyny wirtualnej (w VirtualBox: Host+F9).

### Przebieg

1. `boothound` na VM „przed”: ścieżki 2 i 5 otwarte.
2. Atak: restart, `e` w GRUB, dopisz `systemd.debug_shell`, Ctrl+X, potem Ctrl+Alt+F9. Root bez hasła; w wersji z TPM dysk odblokował się sam.
3. W tej powłoce odpal `boothound`: ścieżka 1 otwarta. `journalctl -u debug-shell.service` pokazuje start jednostki i żadnego logowania.
4. Na żywo ustaw hasło GRUB. Edycja wymaga hasła, więc ścieżka 2 jest zamknięta, ale 5 dalej otwarta: z innego nośnika dane są do wzięcia.
5. VM „po”, ten sam atak: edytora nie ma, a systemd-stub i tak zignorowałby zmienioną cmdline. Dysk nie odblokuje się bez PIN-u.
6. `boothound`: wszystkie ścieżki zamknięte, kod wyjścia 0. Hasło firmware zostaje nieznane i raport tego nie ukrywa.

## Kolejność pracy

1. VM „przed” i atak ręcznie, bez kodu. Jeden wieczór.
2. MVP: fakty o cmdline, jednostce, GRUB i systemd-boot; ścieżki 1–3; raport tekstowy. **(zrobione)**
3. Secure Boot, UKI, LUKS z TPM, dziennik; ścieżki 4–6; `--json`, `--root`, testy na fixture'ach.
4. VM „po”, skrypty demo za `sec_lab_guard`, próba generalna.
5. Sprawozdanie: model zagrożeń, odrzucone alternatywy, ograniczenia.
