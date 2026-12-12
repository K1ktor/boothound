# Demo (krok 4 planu)

Skrypty Bash do pokazu evil maid: atak działa na VM „przed”, nie działa na VM „po”, a `boothound` za każdym razem mówi dlaczego. Przebieg na zajęciach: [SCENARIUSZ.md](SCENARIUSZ.md).

Główna ścieżka to QEMU z OVMF (UEFI z Secure Boot) i swtpm (TPM 2.0). Notatki dla VirtualBoxa są na końcu.

## Układ

```
demo/
  lib/common.sh             wspólne funkcje, bh_guard -> sec_lab_guard
  lib/vm.sh                 ścieżki maszyn, wykrywanie OVMF, monitor QEMU
  host/                     uruchamiane na HOŚCIE
    00-sprawdz-hosta.sh       czy są qemu, OVMF, swtpm, sec_lab_guard (tylko czyta)
    10-utworz-vm.sh           dysk qcow2, własna kopia NVRAM bez kluczy, katalog TPM
    20-uruchom-vm.sh          start QEMU + swtpm; --iso do instalacji
    30-snapshot.sh            zapisz / przywróć dysk + NVRAM + stan TPM
    40-zloty-obraz.sh         ścieżka 6: obraz przez qemu-nbd tylko do odczytu + boothound --root
    klawisz.sh                wysyła Ctrl+Alt+F9 do gościa przez monitor QEMU
  guest/                    uruchamiane W GOŚCIU (skopiuj cały katalog demo/ do maszyny)
    przed-konfiguracja.sh     menu GRUB widoczne, bez hasła; opcja --tpm-pcr7 DEV
    ustaw-haslo-grub.sh       krok 4 demo: hasło GRUB na żywo
    po-konfiguracja.sh        etap1: systemd-boot, editor no, UKI, sbctl; etap2: TPM 7+12 z PIN-em
    sprawdz.sh                boothound + porównanie kodu wyjścia ze scenariuszem
```

Skrypty na hoście działają jako zwykły user (poza `40-zloty-obraz.sh`). Skrypty w gościu, które zmieniają rozruch, wymagają roota; `sprawdz.sh` celowo nie.

## sec_lab_guard

Każdy krok, który coś zmienia (dysk, NVRAM, stan TPM, konfiguracja rozruchu, LUKS), idzie przez funkcję `bh_guard` w [lib/common.sh](lib/common.sh), a ta woła `sec_lab_guard` z zajęć. Repo **nie zawiera** własnej implementacji strażnika: jeśli biblioteki nie ma, skrypt kończy się błędem przed pierwszym krokiem destrukcyjnym.

Skąd się bierze:

```sh
# demo/demo.conf (nie jest w repo) albo zmienna środowiskowa
SEC_LAB_GUARD_LIB=$HOME/sec_lab/sec_lab_guard.sh   # domyślna ścieżka
```

Skrypty robią `source "$SEC_LAB_GUARD_LIB"` i oczekują, że po nim istnieje funkcja `sec_lab_guard`. Plik trzeba też skopiować do gościa.

**Założony interfejs** (do sprawdzenia z wersją z zajęć):

```sh
sec_lab_guard "OPIS KROKU" POLECENIE [ARG...]
```

- pokazuje opis i polecenie, prosi o potwierdzenie,
- po zgodzie wykonuje `POLECENIE ARG...` i zwraca jego kod wyjścia,
- przy odmowie zwraca kod różny od zera (skrypty mają `set -e`, więc się zatrzymują).

Jeśli prawdziwy interfejs jest inny (np. pyta bez opisu albo bierze polecenie jako jeden napis), wystarczy poprawić jedną funkcję: `bh_guard` w `lib/common.sh`. Polecenia złożone (przekierowania, kilka kroków) skrypty podają jako `bash -c '…' _ ARG…`, żeby strażnik zawsze dostawał jedno polecenie z argumentami.

Kroki tylko do odczytu (`qemu-img snapshot -l`, kopie zapasowe, `boothound`) idą przez `bh_run`, które je wypisuje i wykonuje bez pytania.

**Próba na sucho:** `BH_DRY_RUN=1 ./host/10-utworz-vm.sh przed` wypisze każdy krok destrukcyjny z opisem i nic nie zrobi. Nie wymaga strażnika.

## Przygotowanie maszyn (QEMU)

Wymagania na hoście (Debian/Ubuntu): `qemu-system-x86 qemu-utils ovmf swtpm swtpm-tools socat`. Fedora: `qemu-kvm edk2-ovmf swtpm socat`. Arch: `qemu-full edk2-ovmf swtpm socat`. Sprawdź: `./host/00-sprawdz-hosta.sh`.

Pliki maszyn lądują w `~/boothound-vm/{przed,po}` (zmienna `BH_VM_DIR`). Każda maszyna ma **własną kopię NVRAM bez kluczy Secure Boot**, czyli firmware w setup mode: „przed” tak zostaje (Secure Boot wyłączony), „po” dostaje własne klucze przez `sbctl`.

### VM „przed”

1. `./host/10-utworz-vm.sh przed`
2. `./host/20-uruchom-vm.sh przed --iso debian-13-netinst.iso` i zwykła instalacja z GRUB-em.
   - Wersja podstawowa: bez szyfrowania.
   - Wersja mocniejsza: LUKS na root. Debianowy initramfs-tools nie odblokowuje przez TPM2, więc zainstaluj w gościu `dracut tpm2-tools` (Fedora ma to od razu).
3. W gościu, jako root: `demo/guest/przed-konfiguracja.sh` albo `demo/guest/przed-konfiguracja.sh --tpm-pcr7 /dev/vda3`.
   PCR 7 mierzy tylko stan Secure Boot, więc dopisanie `systemd.debug_shell` w GRUB go nie zmienia i dysk odblokuje się sam także po ataku: „mam szyfrowanie, a i tak przegrywam”.
4. Wyłącz maszynę, `./host/30-snapshot.sh zapisz przed`.

### VM „po”

Najprościej na dystrybucji, która ma `sbctl` i `systemd-ukify` w repozytorium (Arch, Fedora). W Debianie 13 `sbctl` może nie być w głównym archiwum: sprawdź `apt policy sbctl` albo użyj binarki z wydań projektu.

1. `./host/10-utworz-vm.sh po`, instalacja z ISO z **LUKS na root** i ESP w `/boot` albo `/efi`.
2. W gościu: pakiety `systemd-boot` (jeśli osobny), `systemd-ukify`, `sbctl`, `tpm2-tools`, `dracut` (albo mkinitcpio z hookiem `sd-encrypt`).
3. `demo/guest/po-konfiguracja.sh etap1`: systemd-boot, `editor no`, `/etc/kernel/cmdline` bez groźnych parametrów, UKI z wbudowaną cmdline w `ESP/EFI/Linux/`, wpisy typu #1 odsunięte (omijałyby wbudowaną cmdline), własne klucze, podpisy.
4. Restart (teraz z Secure Boot), potem `demo/guest/po-konfiguracja.sh etap2`: klucz TPM2 związany z PCR 7+12 i PIN-em.
   Dwa etapy, bo wgranie kluczy zmienia PCR 7: klucz zapieczętowany wcześniej nie odblokowałby dysku.
5. `demo/guest/sprawdz.sh po` (oczekiwany kod 0), wyłącz, `./host/30-snapshot.sh zapisz po`.

Dlaczego PCR 12: przy Secure Boot i wbudowanej cmdline systemd-stub ignoruje cmdline podaną z zewnątrz, a cmdline przekazana z zewnątrz trafia do PCR 12. Zapieczętowanie na PCR 12 sprawia, że każda próba podmiany zmienia ten rejestr i TPM nie wyda klucza. Źródło: [systemd-stub(7)](https://www.freedesktop.org/software/systemd/man/258/sd-stub.html).

### Snapshoty

`./host/30-snapshot.sh zapisz|przywroc|lista przed|po [NAZWA]`. Snapshot obejmuje dysk, NVRAM i stan swtpm: sam dysk nie wystarczy, bo klucze Secure Boot siedzą w NVRAM, a zapieczętowany klucz LUKS w TPM.

### Klawisze i konsola szeregowa

Okno QEMU przechwytuje Ctrl+Alt, więc Ctrl+Alt+F9 wysyłaj z hosta: `./host/klawisz.sh przed ctrl-alt-f9`. Monitor i konsola szeregowa są na gniazdach w katalogu maszyny (`socat - UNIX-CONNECT:~/boothound-vm/przed/serial.sock`). Bez okna: `BH_QEMU_DISPLAY=none` albo `BH_QEMU_DISPLAY=vnc=:1`.

## VirtualBox 7 (notatki)

Nie ma tu skryptów, bo VirtualBox trzyma NVRAM i TPM po swojemu; scenariusz jest ten sam.

- Ustawienia maszyny → System: włącz EFI, TPM 2.0 i Secure Boot (dla „przed” Secure Boot wyłączony).
- Dla `sbctl` firmware musi być w setup mode. VirtualBox domyślnie wgrywa klucze Microsoftu; wyczyść je w menu UEFI (Esc przy starcie → Device Manager → Secure Boot Configuration) albo w nowszych wersjach `VBoxManage modifynvram`. Sprawdź na swojej wersji, zanim pójdziesz na zajęcia.
- Ctrl+Alt+F9 do gościa: Host+F9 (domyślnie Host = prawy Ctrl) albo menu Wejście → Klawiatura.
- Snapshot VirtualBoxa obejmuje NVRAM i stan TPM, więc wystarczy zwykły snapshot maszyny.

## Ustawienia (`demo/demo.conf`)

| Zmienna | Domyślnie | Co |
|---|---|---|
| `SEC_LAB_GUARD_LIB` | `~/sec_lab/sec_lab_guard.sh` | biblioteka z `sec_lab_guard` |
| `BH_DRY_RUN` | `0` | `1` = tylko wypisz kroki |
| `BH_VM_DIR` | `~/boothound-vm` | dyski, NVRAM, TPM, snapshoty |
| `BOOTHOUND_BIN` | `boothound` | binarka audytora |
| `OVMF_CODE`, `OVMF_VARS_TEMPLATE` | wykrywane | firmware z obsługą Secure Boot i pusty NVRAM |
| `BH_VM_RAM`, `BH_VM_CPUS` | `2048`, `2` | zasoby maszyny |
| `BH_QEMU_DISPLAY` | domyślny QEMU | np. `none`, `vnc=:1` |
| `BH_NBD_DEV`, `BH_ROOT_PART`, `BH_ESP_PART` | `/dev/nbd0`, `2`, `1` | dla `40-zloty-obraz.sh` |
| `KERNEL`, `INITRD`, `BH_UKI_NAME` | wykrywane, `boothound-demo` | dla `po-konfiguracja.sh` |

## Sprawdzanie skryptów

```sh
shellcheck -x -P SCRIPTDIR -P SCRIPTDIR/../lib -P SCRIPTDIR/../guest demo/host/*.sh demo/guest/*.sh demo/lib/*.sh
```

Sprawdzone w kontenerze z QEMU 8 i OVMF z Ubuntu 24.04: tworzenie maszyny, start z swtpm (TPM widoczny w `info tpm`), wysyłanie klawiszy przez monitor, zapis i przywrócenie snapshotu, `sprawdz.sh` z bieżącą binarką. Instalacja systemu, `po-konfiguracja.sh` i `40-zloty-obraz.sh` (wymaga modułu `nbd`) czekają na próbę generalną na prawdziwym hoście.
