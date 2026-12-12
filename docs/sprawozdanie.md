# BootHound: audyt łańcucha rozruchu pod kątem ataku z konsoli

> Szkic sprawozdania (krok 5 planu). Miejsca oznaczone **[UZUPEŁNIĆ]** wymagają wyników z próby generalnej albo Twojej decyzji. Szczegóły w osobnych plikach: [model-zagrozen.md](model-zagrozen.md), [odrzucone-alternatywy.md](odrzucone-alternatywy.md), [plan.md](plan.md), scenariusz demo: [../demo/SCENARIUSZ.md](../demo/SCENARIUSZ.md).

**[UZUPEŁNIĆ: autor, data, prowadzący, grupa]** · przedmiot: BSI

## 1. Cel

Odpowiedzieć na pytanie z notatki o `systemd.debug_shell`: **czy osoba z dostępem do konsoli albo do linii poleceń jądra może przejąć ten system?** Notatka kończy się listą kontrolną i propozycją, żeby zamienić ją w audyt (Lynis, OpenSCAP, test w CI obrazów). BootHound jest takim audytem dla jednego, wąskiego zagrożenia, z dowodem w postaci ataku pokazanego na żywo.

## 2. Problem

`systemd.debug_shell` uruchamia na tty9 powłokę roota bez hasła. Jeśli parametr został w konfiguracji po debugowaniu, Ctrl+Alt+F9 wystarczy. Jeśli nie został, atakujący przy konsoli dopisze go sam w menu bootloadera (albo `init=/bin/sh`). Szyfrowanie dysku nie pomaga, gdy TPM wydaje klucz bez PIN-u i bez pomiaru cmdline.

Ten sam problem ma trzy twarze: fizyczny dostęp (evil maid), konsola szeregowa przez BMC/IPMI i złoty obraz, z którego błąd przechodzi na całą flotę.

## 3. Model zagrożeń

Pełny opis: [model-zagrozen.md](model-zagrozen.md). W skrócie:

- **Atakujący:** evil maid (klawiatura i ekran przy rozruchu, może wrócić drugi raz), operator BMC z konsolą szeregową, ktoś z zapisem do obrazu bazowego.
- **Poza zakresem:** atak zdalny bez konsoli, podmieniony firmware, sprzętowy keylogger, DMA, cold boot.
- **Sześć ścieżek ataku** z wagami z tabeli zagrożeń w notatce: zapomniany debug shell, edycja wpisu w menu, root na konsoli szeregowej, root w initrd przed odblokowaniem dysku, dane przy zmienionym rozruchu, złoty obraz.

## 4. Projekt narzędzia

### 4.1 Fakty

Jedenaście faktów, prawie wszystkie z listy kontrolnej w notatce (rozdz. 3–5): groźne parametry w `/proc/cmdline` i w konfiguracji na stałe, debug shell na `ttyS*`, stan `debug-shell.service`, hasło GRUB, edytor systemd-boot, Secure Boot, UKI z wbudowaną cmdline, LUKS z TPM2 (PCR-y, PIN), ślad w dzienniku, hasło firmware (zawsze nieznane). Każdy fakt ma wartość i źródło albo jest nieznany z podanym powodem.

### 4.2 Ścieżki i logika trójwartościowa

Z faktów wyliczane są ścieżki ataku, każda **otwarta**, **zamknięta** albo **nieznana**. Nieznane się przenosi: ścieżka zależna od nieznanego faktu jest nieznana, nigdy zamknięta z braku danych. Znany fakt może jednak rozstrzygnąć sam (np. Secure Boot z UKI zamyka ścieżkę 2, nawet gdy nie wiadomo nic o haśle GRUB). To logika trójwartościowa Kleene'ego (`src/fact.rs`).

Kod wyjścia: 0 tylko gdy wszystkie ścieżki są potwierdzone jako zamknięte; 1 gdy któraś jest otwarta albo nieznana; 2 przy błędnym użyciu. Dzięki temu narzędzie nadaje się do CI obrazów.

### 4.3 Zasady i ich źródła

Każda zasada ma źródło w materiałach o cargo-lbin (tabela w [odrzucone-alternatywy.md](odrzucone-alternatywy.md)):

| Zasada | Źródło |
|---|---|
| tylko czyta; przy otwartej ścieżce gotowa komenda naprawy | rozdz. 7, verify kontra clean |
| działa jako zwykły user, sudo tylko do konkretnego odczytu | rozdz. 2 |
| nieznane to nie OK, raport podaje pokrycie | rozdz. 10, odrzucony audyt RustSec z rozdz. 9 |
| zapis dosłowny, wypowiedź oczyszczona | rozdz. 3, pole `built_with_rustc` |
| kontrakt maszynowy `--json` z `schema: 1` | historia decyzji, wydanie 0.5.0 |
| zero pracy w tle | rozdz. 8 |

**[UZUPEŁNIĆ: jedno zdanie na zasadę, jak ją widać w kodzie lub raporcie, z przykładem z próby generalnej.]**

## 5. Implementacja

- **Rust** (clap, serde, serde_json): jedna binarka, łatwo wrzucić na VM.
- Parsery dostają tekst, nie ścieżki, więc są testowane na plikach z `tests/fixtures/` bez prawdziwej maszyny. Całe I/O przechodzi przez jeden moduł (`src/sys.rs`), dzięki czemu tryb `--root` czyta te same pliki z zamontowanego obrazu.
- Testy: jednostkowe parserów, testy całej binarki na mini-drzewach `tests/fixtures/roots/{przed,po}`, CI z `cargo fmt`, `clippy -D warnings`, `cargo test`.
- **Bash** (`demo/`): przygotowanie maszyn QEMU z OVMF i swtpm, każdy destrukcyjny krok przez `sec_lab_guard` z zajęć.

**[UZUPEŁNIĆ: liczba testów, rozmiar binarki, czas działania na VM.]**

## 6. Demo i wyniki

Dwie maszyny UEFI z TPM 2.0:

| | VM „przed” | VM „po” |
|---|---|---|
| Bootloader | GRUB, menu widoczne, bez hasła | systemd-boot, `editor no` |
| Secure Boot | wyłączony | własne klucze (`sbctl`) |
| Jądro | osobne jądro i initrd, cmdline z menu | UKI z wbudowaną cmdline, podpisane |
| Dysk | bez szyfrowania albo LUKS + TPM tylko na PCR 7 | LUKS + TPM na PCR 7+12 z PIN-em |

Przebieg (szczegóły w [SCENARIUSZ.md](../demo/SCENARIUSZ.md)) i oczekiwane wyniki:

| Krok | Co się dzieje | Oczekiwane ścieżki | Kod | Wynik z próby |
|---|---|---|---|---|
| 1 | audyt „przed” | 2 i 5 otwarte | 1 | **[UZUPEŁNIĆ]** |
| 2 | `e` w GRUB, `systemd.debug_shell`, Ctrl+Alt+F9 | root bez hasła; z TPM dysk odblokowany sam | — | **[UZUPEŁNIĆ]** |
| 3 | audyt w powłoce atakującego + `journalctl` | 1 otwarta; w dzienniku start jednostki, brak logowania | 1 | **[UZUPEŁNIĆ]** |
| 4 | hasło GRUB na żywo | 2 zamknięta, 5 otwarta | 1 | **[UZUPEŁNIĆ]** |
| 5 | ten sam atak na „po” | brak edytora; stub ignoruje cmdline; dysk chce PIN-u | — | **[UZUPEŁNIĆ]** |
| 6 | audyt „po” | wszystkie zamknięte, hasło firmware nieznane | 0 | **[UZUPEŁNIĆ]** |

**[UZUPEŁNIĆ: zrzuty ekranu raportów i tty9, fragment `journalctl`.]**

### Dlaczego „po” jest odporna

- `editor no` usuwa edycję wpisu z menu.
- Przy Secure Boot i wbudowanej cmdline systemd-stub ignoruje cmdline podaną z zewnątrz ([systemd-stub(7)](https://www.freedesktop.org/software/systemd/man/258/sd-stub.html)), więc nawet obejście edytora nic nie da.
- Cmdline podana z zewnątrz byłaby zmierzona do PCR 12; klucz LUKS zapieczętowany na PCR 7+12 nie zostałby wydany. PIN dokłada czynnik, którego atakujący przy konsoli nie ma.
- Wpisy typu #1 (osobne jądro i plik z cmdline) są usunięte z menu, a niepodpisane jądro nie wystartuje przy Secure Boot.

## 7. Odrzucone alternatywy

Pełna lista z uzasadnieniem: [odrzucone-alternatywy.md](odrzucone-alternatywy.md). Najważniejsze:

- **`--fix` i automatyczne utwardzanie:** zła zmiana rozruchu to maszyna, która nie wstaje, a problemy mają kilka poprawnych napraw.
- **„Zamaskuj debug-shell.service i po sprawie”:** edycja menu dalej daje `init=/bin/sh`.
- **Sprawdzanie tylko `/proc/cmdline`:** nie widzi konfiguracji na stałe, jednostki ani obrazu.
- **Jedna ocena 0–100:** chowa „nieznane” za liczbą.
- **Uruchamianie jako root:** większość faktów czyta się bez roota.
- **Lynis / OpenSCAP:** oceniają reguły osobno, bez składania w ścieżki, bez stanu „nieznane”, bez tej samej logiki na obrazie.
- **TPM na samym PCR 7:** dokładnie ta konfiguracja przegrywa w demo.

## 8. Ograniczenia

- Hasło firmware i kolejność rozruchu są zawsze nieznane: z systemu ich nie widać.
- Narzędzie opisuje konfigurację, a nie wykrywa włamania; jedyny ślad to wpis `debug-shell.service` w dzienniku.
- Bez roota stan LUKS bywa nieznany, co jest świadomym kosztem zasady „działa jako zwykły user”.
- grub.cfg jest czytany wprost, bez śledzenia plików dołączanych przez `source`/`configfile` (poza `user.cfg`).
- W trybie `--root` stan firmware i bieżący rozruch są nieznane z definicji.
- Poza modelem: ataki na sam TPM (podsłuch magistrali), firmware, DMA.

**[UZUPEŁNIĆ: ograniczenia wykryte w próbie generalnej.]**

## 9. Wnioski

**[UZUPEŁNIĆ po demo.]** Szkic tezy: pojedyncze zabezpieczenia (maska jednostki, hasło GRUB, szyfrowanie z TPM) każde z osobna przegrywają z atakującym przy konsoli; zamyka to dopiero łańcuch: brak edycji, Secure Boot z UKI z wbudowaną cmdline i TPM związany z pomiarem cmdline albo z PIN-em. Audyt, który składa fakty w ścieżki i nie udaje wiedzy, której nie ma, pokazuje to jednym raportem.

## Załączniki

- A. Raporty `boothound` (tekst i JSON) z każdego kroku demo: `~/boothound-raporty/` po `sprawdz.sh`. **[UZUPEŁNIĆ]**
- B. Skrypty demo: `demo/`.
- C. Notatka o `systemd.debug_shell` i materiały o cargo-lbin (źródła zasad). **[UZUPEŁNIĆ: odnośniki]**
