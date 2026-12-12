# Target: console e fedeltà

Questo documento elenca **tutte le console che multyemu punta a emulare**,
il livello di fedeltà che ci prefiggiamo per ognuna e le specifiche dello
schermo che il front-end dovrà rispettare. È il contratto di destinazione:
[`ROADMAP.md`](ROADMAP.md) dice come arrivarci, [`AMBITIONS.md`](AMBITIONS.md)
elenca il sogno.

## Livelli di fedeltà

Ogni console attraversa questi livelli, uno strato alla volta:

| Livello | Nome | Significato verificabile |
|---|---|---|
| **L0** | Segnaposto | Header/cartuccia riconosciuta, struttura crate e test verdi |
| **L1** | Avviabile | CPU esegue i primi programmi di test; schermo placeholder |
| **L2** | Giocabile | Input + video + audio base: homebrew semplici girano bene |
| **L3** | Compatibile | La maggior parte della libreria commerciale gira con mapper, timing e audio corretti |
| **L4** | Fedele | Timing ciclo-accurato, raster tricks, superate le suite di test della community (es. nestest, Blargg) |

Il livello **minimo accettabile per dichiarare una console "supportata" è L2**.
L3/L4 sono obiettivi dichiarati, raggiunti per strati — mai promessi in una
PR singola.

## Console target

### Fondazione (già nel progetto)

| Console | Anno | CPU | Livello attuale | Livello target |
|---|---|---|---|---|
| NES / Famicom | 1983 | 6502 @ 1,79 MHz | L1 (CPU completa, PPU scanline) | **L4** |
| GBA | 2001 | ARM7TDMI @ 16,78 MHz | L1 (header + branch) | **L3** |
| SNES | 1990 | 65816 @ 3,58 MHz | L0 | **L3** |
| Mega Drive / Genesis | 1988 | 68000 @ 7,6 MHz | L0 | **L3** |

### Prossime (roadmap operativa)

| Console | Anno | CPU | Perché adesso ha senso |
|---|---|---|---|
| CHIP-8 | 1977 | VM interpretata | ~300 righe: modulo di riferimento completo |
| Game Boy / Color | 1989/98 | SM83 @ 4/8 MHz | Documentazione eccellente, analogie col flusso NES |
| Atari 2600 | 1977 | 6507 @ 1,19 MHz | Il 6502 è già fatto; il lavoro vero è il TIA |
| Master System / Game Gear | 1985/90 | Z80 @ 3,58 MHz | VDP condiviso con la famiglia Sega |

### Candidati futuri (decideremo quando la fondazione è solida)

| Console | Anno | CPU | Note |
|---|---|---|---|
| PC Engine / TurboGrafx-16 | 1987 | HuC6280 (6502 esteso) | Sfrutta l'esperienza 6502 |
| Atari 7800 | 1986 | 6502C | RIOT/MARIA, libreria piccola |
| Vectrex | 1982 | 6809 | Vettoriale: sfida display unica |
| Virtual Boy | 1995 | V810 | 2D stereoscopico rosso: display doppio |
| Neo Geo Pocket / Color | 1998/99 | TLC-2-16 | Handheld 16-bit, libreria contenuta |
| WonderSwan / Color | 1999 | NEAC-K1 (16-bit) | Libreria piccola, buona per imparare |
| Atari Lynx | 1989 | 65SC02 @ 4 MHz | Handheld, schermo ruotabile |

### Escluse per ora (console 3D)

N64, PlayStation, Saturn, Dreamcast, 3DS, PSP e successive: richiedono GPU,
timing e infrastrutture (shader, precisione float) che verranno affrontate
solo quando la fondazione 2D è solida. Restano in [`AMBITIONS.md`](AMBITIONS.md)
come sogno, non come impegno.

## Schermo: specifiche di output

Il front-end deve poter presentare ogni console **come l'originale**: risoluzione
nativa, frequenza, aspect ratio e gestione PAL/NTSC corrette. Queste sono le
specifiche che `emu_core::Frame` e il front-end dovranno rispettare.

| Console | Risoluzione nativa | Refresh | Aspect pixel | Note display |
|---|---|---|---|---|
| NES | 256×240 | 60,0988 Hz NTSC / 50,007 Hz PAL | 8:7 (NTSC) → 4:3 | 8 righe di overscan spesso nascoste dal TV |
| SNES | 256×224 (fino a 512×448 hi-res) | 60,0988 / 50,007 Hz | ~4:3 | Modalità 512 e interlacciata; overscan regolabile |
| Mega Drive | 320×224 (H40) / 256×224 (H32) | 59,9227 / 50,0069 Hz | ~4:3 | Region JU vs EU cambia refresh |
| GBA | 240×160 | 59,7275 Hz | 3:2 | LCD senza aspect "TV": pixel quadrati |
| Game Boy | 160×144 | 59,73 Hz | 10:9 | Senza backlight; GB Color ne eredita il formato |
| Atari 2600 | ~160×192 (variabile) | 60 / 50 Hz | dipende dal gioco | Il gioco disegna il proprio timing: risoluzione libera |
| Master System | 256×192 / 256×224 | 60 / 50 Hz | ~4:3 | Come VDP NES-family |
| CHIP-8 | 64×32 | n/a (VM) | pixel larghi 2:1 sull'originale | SCELTO dal front-end: di default 2:1 |

### Funzionalità di presentazione (trasversali a tutte le console)

- [ ] **Scaling intero (pixel-perfect)**: moltiplicatori ×1 ×2 ×3... senza
      distorsione; l'interpolazione è sempre disattivabile
- [ ] **Aspect correction opzionale**: pixel nativi (8:7 NES) o output TV
      (4:3), a scelta dell'utente, ricordato per console
- [ ] **Overscan regolabile**: bordi nascosti dal TV mostrabili o tagliati
- [ ] **PAL / NTSC / region automatica**: il front-end usa il refresh dichiarato
      dal modulo, mai un 60 Hz fisso
- [ ] **Frame pacing corretto**: l'audio guida il timing (come gli emulatori
      maturi), il video segue
- [ ] **Pixel aspect per console** nel formato del `Frame` (campo da aggiungere
      a `emu-core` quando arriva il primo front-end che lo usa)

## Criterio di accettazione "giocabile" (L2)

Una console è dichiarata L2 quando, misurato e non a sensazione:

1. il gioco di test scelto per quella console gira senza glitch evidenti
   per almeno 10 minuti di gioco continuo;
2. input, video e audio rispondono senza ritardi percepibili;
3. il save/reset funziona;
4. i test automatici del modulo passano in CI su tutti e tre gli OS.
