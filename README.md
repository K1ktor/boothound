# BootHound

`boothound` odpowiada na jedno pytanie: **czy osoba z dostępem do konsoli albo do linii poleceń jądra może przejąć ten system?**

Zbiera fakty o łańcuchu rozruchu (cmdline, bootloader, Secure Boot, UKI, LUKS z TPM), wylicza z nich ścieżki ataku i każdej daje stan: **otwarta**, **zamknięta** albo **nieznana**. Tylko czyta, niczego nie zmienia; przy otwartej ścieżce podaje gotową komendę naprawy.

Projekt na zajęcia z bezpieczeństwa (BSI). Pełny plan: [docs/plan.md](docs/plan.md).

## Użycie

```sh
cargo build --release
./target/release/boothound                  # działający system, jako zwykły user
./target/release/boothound --root /mnt/img  # zamontowany obraz VM lub szablon
```

Kod wyjścia: `0` tylko gdy wszystkie ścieżki są potwierdzone jako zamknięte, `1` gdy któraś jest otwarta albo nieznana, `2` przy błędnym użyciu.

## Stan (MVP, krok 2 planu)

| Fakt | Stan |
|---|---|
| Groźne parametry teraz (`/proc/cmdline`) | ✓ |
| Te same na stałe (`/etc/default/grub`, `loader/entries/*.conf`, `/etc/kernel/cmdline`) | ✓ |
| Debug shell na konsoli szeregowej | ✓ |
| `debug-shell.service` (włączona / działa / zamaskowana) | ✓ |
| Hasło GRUB (`superusers` + `password_pbkdf2`, też `user.cfg`) | ✓ |
| Edytor systemd-boot | ✓ |
| Secure Boot | ✓ zmienna EFI; `bootctl`/`sbctl` w kroku 3 |
| UKI z wbudowaną cmdline | krok 3 |
| LUKS z TPM2 | krok 3 |
| Ślad w dzienniku | krok 3 |
| Hasło firmware, rozruch z USB | zawsze nieznane |

Ścieżki 1–3 są oceniane; 4–6 raportowane jako nieznane do kroku 3. `--json` (z polem `schema: 1`) w kroku 3.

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
