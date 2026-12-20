# multyemu

Emulatore multi-piattaforma in Rust: un core con architettura a moduli
(trait comuni per CPU, memoria, video, audio e input) e un front-end
nativo per desktop, a cui si agganciano i moduli delle console.

## Struttura

- `crates/emu-core` — trait e tipi condivisi (framebuffer, input, interfaccia `Emulator`)
- `crates/emu-nes` — Nintendo Entertainment System (mapper NROM/MMC1/UxROM/CNROM)
- `crates/emu-gba` — Game Boy Advance (base: header, memoria, ARM7TDMI con prime istruzioni)
- `crates/emu-chip8` — CHIP-8, completa e giocabile (modulo di riferimento)
- `crates/emu-gb` — Game Boy / Color (SM83 completo + PPU + MBC1, giocabile per ROM solo-MBC1)
- `crates/emu-sms` — Master System / Game Gear (base: Z80 completo + mapper Sega)
- `crates/emu-2600` — Atari 2600 (base: bank switching, TIA/RIOT)
- `crates/emu-pce` — PC Engine / TurboGrafx-16 (base: header HuCard, HuC6280)
- `crates/emu-7800` — Atari 7800 (base: header ATARI7800, Sally, MARIA/RIOT)
- `crates/emu-ngp` — Neo Geo Pocket / Color (base: header SNK, TLCS-900H)
- `crates/emu-snes` — Super Nintendo (base: LoROM/HiROM, 65816 avviato)
- `crates/emu-md` — Mega Drive / Genesis (core 68000 base + mappa memoria; VDP in arrivo)
- `crates/emu-dc` — Dreamcast (base: IP.BIN + prime istruzioni SH-4)
- `crates/emu-frontend` — app nativa (winit + pixels) per Windows, macOS e Linux

I target (console e livelli di fedeltà) sono in [`docs/TARGETS.md`](docs/TARGETS.md);
il piano di sviluppo console per console è in [`docs/ROADMAP.md`](docs/ROADMAP.md);
la visione a lungo termine (salvataggi di stato, TAS, netplay) è in
[`docs/AMBITIONS.md`](docs/AMBITIONS.md).

## Aggiungere una nuova console

Ogni console è una crate separata che implementa il trait `emu_core::Emulator`
(`load_rom`, `reset`, `run_frame`, `frame`, `set_input`, `audio_samples`).
Il front-end la collega senza conoscere i dettagli interni: per aggiungere un
sistema basta creare `crates/emu-<sistema>`, implementare il trait e
registralo nel front-end. La guida passo-passo con l'ordine degli strati
consigliato è in `docs/ROADMAP.md`.

## Compilare

```bash
cargo build --release
```

## Usare

Avvia il programma (`multyemu.exe` dopo `cargo build --release`, oppure
`cargo run --release -p emu-frontend`) e **trascina sopra la finestra** il
file ROM della console: il modulo giusto viene scelto dall'estensione, anche
a sessione già aperta. In alternativa premi **Ctrl+O** e scegli il file dalla
finestra di dialogo di sistema (Windows).

In alternativa alla finestra grafica, la ROM si può passare da riga di comando:

```bash
cargo run --release -p emu-frontend -- /percorso/rom.nes   # NES
cargo run --release -p emu-frontend -- /percorso/rom.gba   # GBA (solo avvio)
cargo run --release -p emu-frontend -- /percorso/rom.gb    # Game Boy (giocabile, solo MBC1)
cargo run --release -p emu-frontend -- /percorso/rom.sms   # Master System (base)
cargo run --release -p emu-frontend -- /percorso/rom.gg    # Game Gear (base)
cargo run --release -p emu-frontend -- /percorso/rom.a26   # Atari 2600 (base)
cargo run --release -p emu-frontend -- /percorso/rom.ch8   # CHIP-8 (giocabile)
cargo run --release -p emu-frontend -- /percorso/rom.pce   # PC Engine (base)
cargo run --release -p emu-frontend -- /percorso/rom.a78   # Atari 7800 (base)
cargo run --release -p emu-frontend -- /percorso/rom.ngp   # Neo Geo Pocket (base)
cargo run --release -p emu-frontend -- /percorso/rom.ngc   # Neo Geo Pocket Color (base)
cargo run --release -p emu-frontend -- /percorso/rom.sfc   # SNES (base)
cargo run --release -p emu-frontend -- /percorso/rom.md    # Mega Drive (base CPU, schermo fermo)
cargo run --release -p emu-frontend -- /percorso/rom.gdi   # Dreamcast (base)
```

### Tasti

| Tasto | Azione |
|---|---|
| **Ctrl+O** | apri una ROM (finestra di sistema, Windows) |
| **F1** | mostra/nasconde l'HUD di debug |
| **F5** | reset della console |
| **ESC** | esci |

CHIP-8 usa la tastiera: la **griglia completa a 16 tasti** è
1234 / QWER / ASDF / ZXCV (giocatori 1 e 2), e le **frecce** raggiungono
direttamente la croce classica 2/4/6/8 usata da BRIX, Matopeli e simili.

Il titolo della finestra mostra console e ROM; se un core arriva alla prima
istruzione che non sa ancora eseguire, la finestra lo dice esplicitamente
(`[CPU ferma]`).

## HUD di debug

L'app disegna in sovrimpressione, nell'angolo in basso a sinistra dello
schermo, un piccolo pannello di debug (disattivabile con **F1**):

- **CHIP-8**: una griglia 4x4 con i 16 tasti del keypad reale, disposti come
  `1 2 3 C / 4 5 6 D / 7 8 9 E / A 0 B F`. Un tasto si illumina quando il
  core lo riceve: se premi una freccia o un tasto e il tasto giusto non si
  accende, il problema è nell'input; se si accende ma il gioco va storto,
  il problema è nel core (quirk o timing).
- **Altre console**: due mini gamepad (giocatore 1 e 2) con croce direzionale
  e i tasti A/B sopra, select/start sotto.
- **CPU ferma**: quando un core si arresta, un bordo rosso appare attorno
  allo schermo (oltre alla scritta nel titolo).

## Tabella di compatibilità

| Console | Stato |
|---|---|
| CHIP-8 | completa e giocabile (modulo di riferimento) |
| NES (NROM/MMC1/UxROM/CNROM) | base completa, in sviluppo attivo |
| GBA | base: header + memoria + CPU avviata |
| Game Boy / Color | giocabile per ROM solo-MBC1 (SM83 + PPU + MBC1), in attesa di collaudo |
| Master System / Game Gear | base: core Z80 completo + mapper Sega (senza VDP) |
| Atari 2600 | base: bank switching + TIA/RIOT |
| PC Engine / TurboGrafx-16 | base: header HuCard + HuC6280 |
| Atari 7800 | base: header ATARI7800 + Sally + MARIA/RIOT |
| Neo Geo Pocket / Color | base: header SNK + TLCS-900H |
| SNES | base: LoROM/HiROM + 65816 avviato |
| Mega Drive | base: core 68000 + mappa memoria (senza VDP) |
| Dreamcast | base: IP.BIN + prime istruzioni SH-4 |
