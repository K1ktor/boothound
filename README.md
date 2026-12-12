# BootHound

`boothound` odpowiada na jedno pytanie: **czy osoba z dostępem do konsoli albo do linii poleceń jądra może przejąć ten system?**

Zbiera fakty o łańcuchu rozruchu (cmdline, bootloader, Secure Boot, UKI, LUKS z TPM), wylicza z nich ścieżki ataku i każdej daje stan: **otwarta**, **zamknięta** albo **nieznana**. Tylko czyta, niczego nie zmienia; przy otwartej ścieżce podaje gotową komendę naprawy.

Projekt na zajęcia z bezpieczeństwa (BSI). Pełny plan: [docs/plan.md](docs/plan.md).

## Użycie

```sh
cargo build --release
./target/release/boothound                  # działający system, jako zwykły user
./target/release/boothound --root /mnt/img  # zamontowany obraz VM lub szablon
./target/release/boothound --json           # kontrakt maszynowy, pole "schema": 1
./target/release/boothound --sudo           # pozwól na sudo do odczytu nagłówka LUKS
```

Bez `--sudo` nagłówek LUKS czyta się tylko jako root (albo z grupą `disk`); inaczej fakt „LUKS z TPM2” jest nieznany, a ścieżka 5 razem z nim. Z `--sudo` boothound przed odczytem wypisze na stderr, co czyta i po co.

Kod wyjścia: `0` tylko gdy wszystkie ścieżki są potwierdzone jako zamknięte, `1` gdy któraś jest otwarta albo nieznana, `2` przy błędnym użyciu.

## Stan (krok 3 planu)

| Fakt | Źródło | Root? |
|---|---|---|
| Groźne parametry teraz | `/proc/cmdline` | nie |
| Te same na stałe | `/etc/default/grub`, `loader/entries/*.conf`, `/etc/kernel/cmdline` | zwykle nie |
| Debug shell na konsoli szeregowej | jak wyżej | nie |
| `debug-shell.service` (włączona / działa / zamaskowana) | `systemctl`, w obrazie dowiązania | nie |
| Hasło GRUB (`superusers` + `password_pbkdf2`, też `user.cfg`) | `grub.cfg` | czasem |
| Edytor systemd-boot | `loader.conf` | czasem |
| Secure Boot | zmienna EFI `SecureBoot`, zapasowo `bootctl status`, `sbctl status` | nie |
| UKI z wbudowaną cmdline | sekcja `.cmdline` w `EFI/Linux/*.efi` (nagłówek PE czytany wprost, bez ukify) | czasem |
| LUKS z TPM2: PCR-y, PIN | `/proc/self/mountinfo` + `/sys/class/block` (czy `/` jest na dm-crypt), `cryptsetup luksDump` | tak (nagłówek) |
| Ślad w dzienniku | `journalctl -u debug-shell.service`, w obrazie `--directory` | grupa systemd-journal |
| Hasło firmware, rozruch z USB | nie da się sprawdzić z systemu | zawsze nieznane |

Wszystkie sześć ścieżek jest ocenianych:

- **4** (initrd): `rd.systemd.debug_shell` teraz albo na stałe. W `--root` liczy się tylko konfiguracja.
- **5** (dane): otwarta, gdy `/` jest nieszyfrowany albo któryś token TPM2 odblokowuje bez PIN-u i bez PCR-u mierzącego cmdline (12 przy UKI i systemd-boot, 8 przy GRUB; podpisana polityka z PCR 11 też wiąże UKI). Samo hasło zamyka 5, ale nie 4. Token clevis jest nieznany, bo `luksDump` nie pokazuje jego polityki.
- **6** (złoty obraz): to, co z ścieżki 1 leży na dysku i przejdzie do klona: parametr na stałe albo włączona jednostka, bez maski. Na obrazie przez `--root`, na żywym systemie z jego konfiguracji.

`--json` (`schema: 1`): `host`, `coverage {checked, total, unknown}`, `exit_code`, `facts[] {id, label, state: known|unknown, value, source, reason}`, `paths[] {id, title, state: open|closed|unknown, severity, reason, why[], fix}`. Wartości z plików idą do JSON-a dosłownie, na terminal bez znaków sterujących.

## Architektura

```
src/
  main.rs        CLI (clap), tryb --root, kody wyjścia
  fact.rs        Fact<T> = Known{value, source} | Unknown{reason}; logika trójwartościowa
  sys.rs         jedyne miejsce z I/O: pliki (z --root) i polecenia (tylko na żywo)
  facts/         po jednym pliku na obszar; parsery biorą &str, nie ścieżki
    mod.rs       struct Facts + collect(&Sys)
  paths.rs       Facts -> Vec<AttackPath>
  report.rs      raport tekstowy, clean() dla terminala
tests/
  fixtures/      przykładowe cmdline, grub.cfg, loader.conf, wyniki systemctl
  fixtures/roots/{przed,po}   mini-drzewa plików do testów --root
  cli.rs         testy całej binarki
demo/            skrypty Bash za sec_lab_guard (krok 4)
docs/            plan, model zagrożeń, odrzucone alternatywy
```

Zasady przy dodawaniu faktu:

1. Parser w `src/facts/<obszar>.rs` przyjmuje tekst (`&str` / `&[u8]`) i ma testy na pliku z `tests/fixtures/<obszar>/`.
2. I/O tylko przez `Sys` (`read`, `list_dir`, `run`), żeby działał `--root`.
3. Fakt to `Fact<T>`: brak pliku, brak uprawnień albo tryb `--root` daje `Unknown` z powodem, nigdy cichy fałsz.
4. Ścieżka w `paths.rs` składa warunki funkcjami `and`/`or`/`not`/`any` z `fact.rs`, więc nieznane przenosi się samo.

```sh
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```
