# Model zagrożeń

> Szkielet do sprawozdania (krok 5 planu). Uzupełnić po próbie generalnej.

## Pytanie

Czy osoba z dostępem do konsoli albo do linii poleceń jądra może przejąć ten system?

## Atakujący

| Kto | Co ma | Przykład |
|---|---|---|
| Evil maid | fizyczny dostęp do klawiatury i ekranu przy rozruchu, kilka minut, może wrócić drugi raz | sprzątanie hotelu, serwerownia, laptop zostawiony w sali |
| Operator BMC/IPMI | konsola szeregowa przez sieć zarządzającą (SOL) | przejęte konto BMC, wspólna sieć OOB |
| Wpływ na obraz bazowy | zapis do szablonu VM / złotego obrazu | pipeline CI obrazów, szablon w chmurze |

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
