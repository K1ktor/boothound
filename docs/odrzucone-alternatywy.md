# Odrzucone alternatywy i zasady projektu

> Prowadzący ocenia uzasadnienie, nie sam wybór, więc każda decyzja ma powód i odrzuconą alternatywę.
> Odwołania do rozdziałów dotyczą materiałów o cargo-lbin.

## Zasady

| Zasada | Jak w BootHound | Źródło |
|---|---|---|
| Tylko czyta, bez `--fix` | przy otwartej ścieżce gotowa komenda naprawy do wklejenia | rozdz. 7, verify kontra clean |
| Działa jako zwykły user | sudo tylko do konkretnego odczytu, po zdaniu z powodem; bez sudo fakt jest nieznany | rozdz. 2 |
| Nieznane to nie OK | raport podaje pokrycie „sprawdzono X z 11 faktów” | rozdz. 10; odrzucony audyt RustSec, rozdz. 9 |
| Zapis dosłowny, wypowiedź oczyszczona | JSON bez zmian, terminal bez znaków sterujących (`report::clean`) | rozdz. 3, pole `built_with_rustc` |
| Kontrakt maszynowy | `--json` z polem `schema: 1` | historia decyzji, wydanie 0.5.0 |
| Zero pracy w tle | bez demona i bez sieci | rozdz. 8 |

## Odrzucone

**`--fix` i automatyczne utwardzanie.** Zła zmiana rozruchu to maszyna, która nie wstaje. Większość problemów ma kilka poprawnych napraw (np. hasło GRUB albo UKI), a wybór należy do administratora.

**„Zamaskuj debug-shell.service i po sprawie”.** Edycja menu dalej daje `init=/bin/sh`; notatka o systemd.debug_shell mówi to wprost. Dlatego ścieżka 2 jest osobna i nie zależy od maski.

**Sprawdzanie tylko `/proc/cmdline`.** Nie widzi konfiguracji na stałe, włączonej jednostki ani obrazu bazowego (ścieżka 6).

**Jedna ocena 0–100.** Chowa „nieznane” za liczbą. Zamiast tego stan każdej ścieżki i jawne pokrycie.

**Uruchamianie całości jako root.** Większość faktów czyta się bez roota; root zwiększa powierzchnię i uczy złego nawyku.

**Gotowce (Lynis, OpenSCAP).** TODO: uzasadnić w sprawozdaniu (pokrycie tych konkretnych ścieżek, model trójstanowy, tryb `--root`).
