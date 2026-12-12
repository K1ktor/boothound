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

**Gotowce (Lynis, OpenSCAP) zamiast własnego narzędzia.** Notatka o systemd.debug_shell sama je proponuje i warto je przywołać w sprawozdaniu. Mają pojedyncze reguły na hasło bootloadera (np. Lynis BOOT-5122, reguła SCAP Security Guide `grub2_password`), ale oceniają każdą regułę osobno: zaliczona albo nie. Brakuje trzech rzeczy, na których stoi BootHound:
- składania faktów w ścieżki ataku: hasło GRUB jest bez znaczenia, gdy jest Secure Boot z UKI, a TPM bez PIN-u jest groźny tylko bez PCR z cmdline;
- stanu „nieznane” z powodem zamiast cichego pominięcia testu;
- tej samej logiki na działającej maszynie i na zamontowanym obrazie (`--root`).
BootHound ich nie zastępuje: to wąskie narzędzie na jedno pytanie, a Lynis/OpenSCAP zostają do szerokiego audytu.

## Demo

**Własna implementacja `sec_lab_guard` w repo.** Funkcja pochodzi z zajęć; kopia „na wzór” rozjechałaby się z oryginałem, a demo udawałoby zabezpieczenie, którego nie ma. Skrypty ładują ją z konfigurowalnej ścieżki i bez niej kończą się błędem przed pierwszym krokiem destrukcyjnym. Założony interfejs jest opisany w `demo/README.md`, a dopasowanie go to zmiana jednej funkcji (`bh_guard`).

**Jedna maszyna przełączana między „przed” i „po”.** Przełączanie trwa (klucze w NVRAM, ponowne zapieczętowanie TPM) i na zajęciach łatwo o pomyłkę. Dwie maszyny ze snapshotami dają powtarzalny pokaz.

**Snapshot samego dysku.** Klucze Secure Boot są w NVRAM UEFI, a zapieczętowany klucz LUKS w stanie TPM; po przywróceniu samego dysku „po” nie odblokuje się. `30-snapshot.sh` zapisuje wszystkie trzy.

**VirtualBox jako główna ścieżka.** Działa (EFI, Secure Boot, TPM 2.0 od wersji 7), ale stan NVRAM i TPM jest schowany w plikach maszyny, a czyszczenie kluczy do setup mode zależy od wersji. QEMU z OVMF i swtpm daje te same rzeczy jako zwykłe pliki, które skrypt może skopiować, i sterowanie przez monitor (Ctrl+Alt+F9 bez walki z przechwytywaniem klawiatury). VirtualBox zostaje w notatkach.

**TPM związany z PCR 7 na VM „po”.** To jest właśnie słaba konfiguracja z wersji mocniejszej „przed”: PCR 7 nie widzi zmiany cmdline. Na „po” PCR 7+12 i PIN. Rozważony PCR 11 z podpisaną polityką (`systemd-measure`) jest lepszy przy aktualizacjach jądra, ale dokłada klucz do podpisu polityki i nie zmienia wyniku pokazu.

**`kernel-install` z `layout=uki` zamiast ręcznego `ukify build`.** W produkcji lepszy (przebudowuje UKI przy aktualizacji jądra), ale ukrywa kroki, które na zajęciach mają być widoczne. Skrypt mówi o tym na końcu etapu 1.

**Automatyczna instalacja gości (preseed/kickstart).** Oszczędza czas przy wielu powtórzeniach, ale każda dystrybucja ma inny format, a maszyny i tak przygotowuje się raz i trzyma w snapshotach.
