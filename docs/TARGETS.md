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
| NES / Famicom | 1983 | 6502 @ 1,79 MHz | L1 (CPU+PPU, mapper 0/2/3) | **L4** |
| GBA | 2001 | ARM7TDMI @ 16,78 MHz | L1 (header + istruzioni dati/memoria con registro e shift) | **L3** |
| SNES | 1990 | 65816 @ 3,58 MHz | L1 (65816 avviato in modalità emulazione) | **L3** |
| Mega Drive / Genesis | 1988 | 68000 @ 7,6 MHz | L0 | **L3** |
| CHIP-8 | 1977 | VM interpretata | **L2 — completa e giocabile** (modulo di riferimento) | L2 ✅ |
| Game Boy / Color | 1989/98 | SM83 @ 4/8 MHz | L0 (header + MBC + stub SM83) | **L3** |
| Atari 2600 | 1977 | 6507 @ 1,19 MHz | L0 (bank switching + stub TIA/RIOT) | **L3** |
| Master System / Game Gear | 1985/90 | Z80 @ 3,58 MHz | L0 (header + stub Z80) | **L3** |
| PC Engine / TurboGrafx-16 | 1987 | HuC6280 @ 7,16 MHz | L0 (header HuCard + stub HuC6280) | **L3** |
| Atari 7800 | 1986 | Sally 6502C @ 1,79 MHz | L0 (header ATARI7800 + stub Sally/MARIA/RIOT) | **L3** |
| Neo Geo Pocket / Color | 1998/99 | TLCS-900H @ 6,14 MHz | L0 (header SNK + stub TLCS-900H) | **L2** |

### Candidati futuri (decideremo quando la fondazione è solida)

| Console | Anno | CPU | Note |
|---|---|---|---|
| Vectrex | 1982 | 6809 | Vettoriale: sfida display unica |
| Virtual Boy | 1995 | V810 | 2D stereoscopico rosso: display doppio |
| WonderSwan / Color | 1999 | NEAC-K1 (16-bit) | Libreria piccola, buona per imparare |
| Atari Lynx | 1989 | 65SC02 @ 4 MHz | Handheld, schermo ruotabile |

### Lista completa dei desideri (2D)

Oltre alle fondazione e alle prossime, queste sono le console 2D che vogliamo
arrivare a emulare. **Ogni console di questa lista riceverà almeno la base L0**
(parser cartuccia + crate strutturata + test): la base è sempre fattibile,
il resto arriva per strati.

| Console | Anno | CPU | Difficoltà stimata oltre la base |
|---|---|---|---|
| SG-1000 | 1983 | Z80 | bassa — molto in comune con Master System |
| ColecoVision | 1982 | Z80 | bassa — TMS9918 condiviso con SG-1000/SMS |
| Atari 5200 | 1982 | 6502 | bassa — famiglia 2600/7800 |
| Vectrex | 1982 | 6809 | media — display vettoriale: sfida presentazione unica |
| Virtual Boy | 1995 | V810 | media — 2D stereoscopico rosso, display doppio |
| Neo Geo AES/MVS | 1990 | 68000 + Z80 | alta — arcade di fascia alta, ma stesso core del Mega Drive |
| WonderSwan / Color | 1999 | NEAC-K1 | media — libreria piccola, buona per imparare |
| Atari Lynx | 1989 | 65SC02 | media — handheld, schermo ruotabile |
| Sega 32X | 1994 | 2× SH-2 | alta — add-on ibrido sopra il Mega Drive |
| Arcade (CPS-1/CPS-2 e simili) | anni '80-'90 | varia | lontana — richiede un sistema di driver per schede |

### Sogni 3D (lista dei desideri, non impegno)

Le console 3D **sono nella lista dei desideri** con la stessa regola: prima o
poi almeno la base L0. Ma la loro L2+ richiede infrastrutture che non
costruiremo finché la fondazione 2D non è solida: GPU/shader, timing 3D,
precisione float e reverse engineering in quantità. Nessuna di queste è
promessa, e nessuna guasterà se arriva tardi.

| Console | Anno | CPU | Ostacolo principale oltre la base |
|---|---|---|---|
| Nintendo DS | 2004 | ARM9 + ARM7 | 3D low-level + doppio schermo; molto 2D: forse la prima del gruppo |
| Nintendo 64 | 1996 | MIPS R4300 | RDP microcode per gioco |
| PlayStation 1 | 1994 | MIPS R3000A | GTE + CD-ROM; ampiamente documentata |
| Sega Saturn | 1994 | 2× SH-2 + SCU | dual-CPU notoriamente difficile |
| Dreamcast | 1998 | SH-4 | PowerVR2 + GD-ROM — **prime istruzioni SH-4 già presenti**: il modulo preferito del fondatore 😄 |
| Game Boy... Advance → Nintendo 3DS | 2011 | ARM11 dual-core | OS, 3D, firmware |
| PSP | 2004 | MIPS R4000 | GE + firmware Sony |
| GameCube / Wii | 2001/06 | PowerPC Gekko/Broadway | GPU ATi + IOS |
| PlayStation 2 | 2000 | MIPS Emotion Engine | VU + GS: il boss finale |
| Xbox / Xbox 360 | 2001/05 | x86 / PPC | firmware e GPU proprietarie |
| Switch (homebrew/software) | 2017 | ARM Cortex-A57 | fattibile solo come reimplementazione software |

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
| PC Engine | 256×239 (fino a 352 wide) | 59,82 / 50,3 Hz | ~4:3 | VDC: il gioco sceglie la finestra attiva |
| Atari 7800 | 320×228 / 160×228 | ~60 / ~50 Hz | ~4:3 | Display list MARIA: zona visibile a gioco |
| Neo Geo Pocket / Color | 160×152 | ~60 Hz | ~10:9 | NGP mono: 4 toni; NGPC: palette 48 colori |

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

## Il patto di fondo

1. **Ogni console della lista riceve almeno la base L0** — nessuna eccezione.
2. L'ordine con cui si sale di livello lo decide sempre la roadmap, una
   console alla volta, a strati piccoli.
3. Il livello minimo per dire "supportata" resta L2; tutto ciò che è sotto
   si chiama onestamente base o segnaposto.
4. I sogni 3D non guastano se arrivano tardi: il progetto è fatto per
   durare e per essere ripreso da chiunque, in qualsiasi punto.
5. **La lista è chiusa**: ~32 target bastano. Nuove proposte entrano solo
   sostituendo qualcosa, mai allargando.

## Criterio di accettazione "giocabile" (L2)

Una console è dichiarata L2 quando, misurato e non a sensazione:

1. il gioco di test scelto per quella console gira senza glitch evidenti
   per almeno 10 minuti di gioco continuo;
2. input, video e audio rispondono senza ritardi percepibili;
3. il save/reset funziona;
4. i test automatici del modulo passano in CI su tutti e tre gli OS.
