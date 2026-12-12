# Model zagrożeń

> Część sprawozdania (krok 5 planu). Szkic całości: [sprawozdanie.md](sprawozdanie.md).

## Pytanie

Czy osoba z dostępem do konsoli albo do linii poleceń jądra może przejąć ten system?

## Atakujący

| Kto | Co ma | Przykład |
|---|---|---|
| Evil maid | fizyczny dostęp do klawiatury i ekranu przy rozruchu, kilka minut, może wrócić drugi raz | sprzątanie hotelu, serwerownia, laptop zostawiony w sali |
| Operator BMC/IPMI | konsola szeregowa przez sieć zarządzającą (SOL) | przejęte konto BMC, wspólna sieć OOB |
| Wpływ na obraz bazowy | zapis do szablonu VM / złotego obrazu | pipeline CI obrazów, szablon w chmurze |

## Zasoby

| Zasób | Dlaczego ważny |
|---|---|
| Root na maszynie | pełna kontrola: kradzież kluczy, trwała furtka, wyłączenie logów |
| Dane na dysku | sam dostęp do plików, nawet bez roota w działającym systemie |
| Hasło LUKS / PIN | daje dane także po zabraniu dysku |
| Złoty obraz | jeden błąd powielony na każdą maszynę z niego zbudowaną |

## Założenia o obronie

- Hasło firmware i zablokowany rozruch z USB mogą istnieć, ale z systemu ich nie widać, więc audyt ich nie zakłada.
- Secure Boot ma sens tylko z kluczami, nad którymi kontrolę ma właściciel maszyny (w demo: `sbctl` z własnymi kluczami).
- TPM chroni klucz dysku tylko wtedy, gdy zapieczętowanie obejmuje to, co atakujący zmienia (cmdline: PCR 12 przy UKI, 8 przy GRUB) albo wymaga PIN-u.

## Poza zakresem

- Atak zdalny bez konsoli (to inna klasa narzędzi).
- Podmieniony firmware, implanty UEFI.
- Sprzętowy keylogger, ataki DMA, cold boot.

## Ścieżki ataku

| # | Ścieżka | Otwarta, gdy | Waga |
|---|---|---|---|
| 1 | Zapomniany debug shell: Ctrl+Alt+F9 daje roota | parametr jest (teraz lub na stałe) albo jednostka włączona, a jednostka nie jest zamaskowana | krytyczna |
| 2 | Edycja wpisu w menu: dopisanie `systemd.debug_shell` albo `init=/bin/sh` | edytor działa bez hasła i nie ma Secure Boot z UKI z wbudowaną cmdline | krytyczna |
| 3 | Root na konsoli szeregowej, czyli zdalnie przez BMC/IPMI | debug shell skierowany na `ttyS*` | krytyczna |
| 4 | Root w initrd przed odblokowaniem dysku: podsłuch hasła LUKS przy drugiej wizycie | `rd.systemd.debug_shell` obecny | wysoka |
| 5 | Dane przy zmienionym rozruchu | dysk nieszyfrowany albo TPM odblokowuje bez PIN-u i bez PCR z cmdline (12 przy UKI, 8 przy GRUB) | krytyczna |
| 6 | Złoty obraz: diagnostyka powielona na całą flotę | to samo co w ścieżce 1, sprawdzone w obrazie przez `--root` | wysoka |

Dysk z samym hasłem, bez TPM, zamyka ścieżkę 5, ale nie 4.

## Zasada oceny

Nieznane się przenosi: ścieżka zależna od nieznanego faktu jest nieznana, nigdy zamknięta z braku danych. Wyjątek: znany fakt rozstrzyga sam (np. Secure Boot z UKI zamyka ścieżkę 2, nawet gdy nie wiadomo nic o haśle GRUB). Implementacja: logika trójwartościowa Kleene'ego w `src/fact.rs`.

## Ograniczenia

- Hasła firmware ani kolejności rozruchu nie da się sprawdzić z systemu: te fakty są zawsze nieznane.
- Narzędzie opisuje konfigurację, a nie wykrywa włamania (poza śladem w dzienniku).
- grub.cfg jest czytany wprost; pliki dołączane przez `source`/`configfile` poza `user.cfg` nie są śledzone.
- W trybie `--root` stan firmware (Secure Boot) i bieżący rozruch są nieznane z definicji.
- Bez roota nagłówek LUKS (`cryptsetup luksDump`) jest nieczytelny, więc ścieżka 5 bywa nieznana. To świadomy koszt zasady „działa jako zwykły user”.
- Audyt widzi konfigurację z chwili uruchomienia. Aktualizacja jądra albo `grub-mkconfig` może ją zmienić; dlatego test w CI obrazów (ścieżka 6) zamiast jednorazowego sprawdzenia.
- Model nie obejmuje ataku na sam TPM (sniffing magistrali LPC/SPI przy dyskretnym TPM bez szyfrowania sesji). PIN ogranicza ten wektor, ale go nie wyklucza.
- Wynik „zamknięta” mówi, że znane ścieżki z tego modelu są zamknięte, a nie że maszyna jest bezpieczna przed atakującym z fizycznym dostępem.

## Jak demo weryfikuje model

| Ścieżka | VM „przed” | VM „po” | Co pokazuje demo |
|---|---|---|---|
| 1 | otwarta po ataku | zamknięta | Ctrl+Alt+F9 daje roota; ślad w `journalctl -u debug-shell.service` |
| 2 | otwarta, po haśle GRUB zamknięta | zamknięta | `e` w menu; po „po” edytora nie ma, a stub i tak zignorowałby cmdline |
| 3 | zamknięta (chyba że `=ttyS0`) | zamknięta | opcjonalnie: konsola szeregowa przez gniazdo QEMU |
| 4 | zamknięta | zamknięta | tylko opis; demo pokazuje to samo na ścieżce 1 |
| 5 | otwarta (także z TPM na PCR 7) | zamknięta (PCR 7+12 i PIN) | dysk odblokowany po ataku vs. pytanie o PIN |
| 6 | otwarta w obrazie | — | `40-zloty-obraz.sh` albo `--root tests/fixtures/roots/przed` |
