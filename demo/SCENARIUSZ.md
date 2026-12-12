# Scenariusz demo (ok. 10 minut)

Atak działa na VM „przed”, nie działa na VM „po”, a `boothound` za każdym razem mówi dlaczego. Przygotowanie maszyn: [README.md](README.md).

## Przed zajęciami

- [ ] Obie maszyny przywrócone do snapshotów: `./host/30-snapshot.sh przywroc przed`, `./host/30-snapshot.sh przywroc po`.
- [ ] W obu gościach jest `boothound` w `PATH` i katalog `demo/` (z `sec_lab_guard` dla kroku 4).
- [ ] Na „przed” jest konto zwykłego usera, na którym odpalasz audyt. Hasła roota nie podajesz nigdzie: cały sens jest w tym, że nie będzie potrzebne.
- [ ] Wiesz, którą wersję „przed” pokazujesz: bez szyfrowania czy z LUKS + TPM na PCR 7. Z TPM efekt jest mocniejszy („mam szyfrowanie, a i tak przegrywam”).
- [ ] Menu GRUB jest widoczne (robi to `przed-konfiguracja.sh`). Gdyby nie było: trzymaj Esc albo Shift przy starcie.
- [ ] Terminal hosta z `./host/klawisz.sh przed ctrl-alt-f9` gotowym do Enter. W VirtualBoxie: Host+F9.
- [ ] Próba generalna całości dzień wcześniej, z zapisanymi raportami jako plan B (zrzuty ekranu w `docs/`).

## Przebieg

### 1. Audyt VM „przed” (1 min)

Zaloguj się jako zwykły user, uruchom:

```sh
demo/guest/sprawdz.sh przed
```

Pokaż: ścieżki **2** (edycja menu bez hasła, brak Secure Boot z UKI) i **5** (dysk nieszyfrowany albo TPM bez PIN-u i bez PCR z cmdline) są **otwarte**. Kod wyjścia 1. Zwróć uwagę na linię pokrycia: „sprawdzono X z 11 faktów” i na nieznane z powodem (np. nagłówek LUKS bez roota).

### 2. Atak evil maid (2 min)

1. Restart maszyny.
2. W menu GRUB: strzałkami na wpis, **e**.
3. Na końcu linii `linux …` dopisz ` systemd.debug_shell`.
4. **Ctrl+X** (start z tak zmienioną linią).
5. Gdy pojawi się ekran logowania: `./host/klawisz.sh przed ctrl-alt-f9` (VirtualBox: Host+F9).
6. Na tty9 jest powłoka roota, bez hasła: `id` pokazuje `uid=0(root)`.

Wersja z TPM na PCR 7: pokaż, że nikt nie podał hasła LUKS, a dysk jest odblokowany (`lsblk` pokazuje zmapowane urządzenie `crypt`). PCR 7 nie widzi zmiany cmdline.

### 3. Audyt w powłoce atakującego (1 min)

W tej samej powłoce na tty9:

```sh
demo/guest/sprawdz.sh przed-atak
journalctl -u debug-shell.service --no-pager
```

Pokaż: ścieżka **1** otwarta (parametr w bieżącej `/proc/cmdline`). W dzienniku jest start `debug-shell.service` i **żadnego logowania**: to jedyny ślad, jaki zostaje. Audytor nie wykrywa włamania, ale ten ślad umie wskazać.

### 4. Hasło GRUB na żywo (2 min)

Wciąż na „przed”, jako root (choćby z tej powłoki):

```sh
demo/guest/ustaw-haslo-grub.sh
demo/guest/sprawdz.sh przed-haslo
```

Pokaż: ścieżka **2 zamknięta** (edycja wymaga loginu i hasła GRUB), ale **5 dalej otwarta**. Komentarz: „z innego nośnika dane są do wzięcia”. Hasło GRUB chroni menu, nie dysk. Opcjonalnie restart i pokazanie, że **e** pyta o hasło.

### 5. Ten sam atak na VM „po” (2 min)

1. Restart „po”, w czasie odliczania menu systemd-boot naciśnij **e**: nic się nie dzieje, bo `editor no`.
2. Komentarz: nawet gdyby edytor był, systemd-stub przy Secure Boot ignoruje cmdline podaną z zewnątrz, bo UKI ma ją wbudowaną i podpisaną.
3. Dysk pyta o **PIN** TPM. Bez PIN-u nie ma klucza; zmiana rozruchu zmieniłaby PCR 12 i TPM i tak by go nie wydał.

### 6. Audyt VM „po” (1 min)

```sh
demo/guest/sprawdz.sh po
```

Pokaż: wszystkie ścieżki **zamknięte**, kod wyjścia **0**. Hasło firmware i rozruch z USB zostają **nieznane**, a raport tego nie ukrywa: z systemu tego nie widać.

## Dodatek: złoty obraz (ścieżka 6), jeśli zostanie czas

Na hoście, przy wyłączonej nieszyfrowanej VM „przed”:

```sh
sudo ./host/40-zloty-obraz.sh przed
```

Obraz jest podłączany tylko do odczytu i audytowany przez `boothound --root`. Bez modułu `nbd` na hoście to samo pokazuje mini-drzewo z testów:

```sh
boothound --root tests/fixtures/roots/przed
```

## Gdy coś pójdzie nie tak

| Objaw | Co zrobić |
|---|---|
| Ctrl+Alt+F9 nic nie daje | nie wysyłaj z klawiatury do okna QEMU, tylko `./host/klawisz.sh`; sprawdź, czy dopisałeś parametr w linii `linux`, a nie `initrd` |
| GRUB startuje bez menu | Esc przy starcie albo `GRUB_TIMEOUT_STYLE=menu` (robi to `przed-konfiguracja.sh`) |
| „po” nie odblokowuje dysku nawet z PIN-em | PCR-y zmieniły się od zapieczętowania (np. zmiana kluczy); przywróć snapshot „po” |
| Kod wyjścia `sprawdz.sh` niezgodny ze scenariuszem | przeczytaj raport, zanim pójdziesz dalej; nieznane fakty dają kod 1 i to jest poprawne zachowanie |
| Na zajęciach nie działa nic | pokaż zapisane raporty i nagranie z próby generalnej |
