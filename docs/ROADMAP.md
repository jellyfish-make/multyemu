# Roadmap di multyemu

Principio guida: **strati piccoli e verificabili, una console alla volta**.
Ogni modulo è una crate indipendente che implementa il trait
`emu_core::Emulator`; il front-end lo usa senza conoscerne l'interno.
Una base lasciata a metà deve sempre compilare, avere test verdi e dire
esattamente dove si è fermata (i metodi `Step::Unimplemented` fermano
l'emulazione sul primo opcode non ancora gestito: è il punto di ripartenza).

## Stato per console

### NES — il modulo più avanzato
- ✅ Parser iNES, mapper 0 (NROM 16/32KB), mirroring H/V
- ✅ Mapper 2 (UxROM) e 3 (CNROM) con bank switching
- ✅ CPU 6502 completa (opcode ufficiali, cicli con penalità)
- ✅ PPU: scroll loopy, background + sprite, sprite-0 hit, vblank/NMI, OAM DMA
- ✅ Controller standard, APU segnaposto
- ⬜ Prossimi strati: mapper 1 (MMC1) → APU (2 onde quadre, triangolo, noise,
  DMC) → timing PPU dot-by-dot (raster mid-scanline)
- 📚 Riferimenti: [NESdev Wiki](https://www.nesdev.org/wiki/NES_reference_guide)

### GBA — base
- ✅ Header cartuccia con checksum, memoria (EWRAM/IWRAM/VRAM), bus ROM
- ✅ ARM7TDMI: branch (B/BL), istruzioni dati con immediato (mov/add/sub/cmp/
  and/orr/mvn... con flag), LDR/STR/LDRB/STRB a indirizzamento immediato;
  si ferma sul primo opcode non implementato
- ⬜ Prossimi strati: addressing register/shifted → altri gruppi di istruzioni →
  Thumb → BIOS boot → PPU (modalità 0-2) → APU → timer/DMA/IRQ
- 📚 Riferimenti: [GBATEK](https://problemkaputt.de/gbatek.htm),
  [Tonc](https://www.coranac.com/tonc/text/toc.htm)

### CHIP-8 — completa, modulo di riferimento
- ✅ Tutti gli opcode, timer audio/ritardo, beep
- ✅ Display 64×32, keypad a 2 giocatori (mappato sulla tastiera nel front-end)
- ✅ 13 test; è l'esempio end-to-end da copiare per i nuovi moduli
- 📚 Riferimenti: [Cowgod's Chip-8 Reference](http://devernay.free.fr/hackman/c8.html)

### Game Boy / Color — base L0
- ✅ Parser header (logo Nintendo, checksum, titolo), rilevamento MBC
- ✅ SM83: registri + istruzioni di avvio; si ferma sul primo opcode non gestito
- ⬜ Prossimi strati: core SM83 completo → PPU (BG + window + sprite) →
  MBC1/2/3/5 attive → timer/APU → CGB (doppia velocità, palette)
- 📚 Riferimenti: [Pan Docs](https://gbdev.io/pandocs/)

### Atari 2600 — base L0
- ✅ Rilevamento schema di bank switching (2K/4K/F8/F6/F4)
- ✅ Struttura TIA + RIOT (RAM 128 byte); si ferma sul primo opcode non gestito
- ⬜ Prossimi strati: 6507 (quasi un 6502: riutilizzo) → TIA reale (WSYNC,
  HMOVE, collisioni, sprite) → audio → profili per gioco (sticky)
- 📚 Riferimenti: [Stella Programmer's Guide](https://problemkaputt.de/2600.htm)

### Master System / Game Gear — base L0
- ✅ Header TMR SEGA (con/eccezioni), rilevamento regionale, GameGear 160×144
- ✅ Z80: registri + struttura; si ferma sul primo opcode non gestito
- ⬜ Prossimi strati: core Z80 completo → VDP (modalità 4) → PSG SN76489 →
  porte controller, paletta GG
- 📚 Riferimenti: [SMS Power! docs](https://www.smspower.org/Development/Docs)

### SNES — segnaposto strutturato
- ✅ Rilevamento LoROM/HiROM con verifica checksum, registro titolo
- ✅ Registro 65816 (solo modello, nessuna istruzione)
- ⬜ Prossimi strati: core 65816 (eredita molto dal 6502 del NES!) →
  PPU BG modes 0-2 → sprite → APU/DSP (S-SMP: core simile al 6502) → DMA
- 📚 Riferimenti: [SNESdev Wiki](https://snes.nesdev.org/),
  [Fullsnes](https://problemkaputt.de/fullsnes.htm)

### Mega Drive / Genesis — segnaposto strutturato
- ✅ Header ROM SEGA (nomi, regione, checksum), vettori 68000 (SSP/PC)
- ✅ Registro MC68000 (solo modello)
- ⬜ Prossimi strati: core 68000 (opcode base: move, add/sub, bcc, lea) →
  VDP (modalità H32/H40, layer A/B) → PSG + YM2612 → porte controller
- 📚 Riferimenti: [MD docs su Sega Retro](https://segaretro.org/),
  [SGDK docs](https://github.com/Stephane-D/SGDK)

### Dreamcast — base L0 (la preferita del fondatore)
- ✅ Header IP.BIN (magic, regioni, prodotto, boot file, titolo, maker)
- ✅ Registro SH-4 + entry point $8C008000 (dove il BIOS salta su IP.BIN)
- ⬜ Prossimi strati: immagini disco (GDI/CDI/CHD, de-scrambling) → core SH-4
  (istruzioni base) → AICA (audio) → PowerVR2 (TA + tile renderer)
- 📚 Riferimenti: [Dreamcast programming (Marcus Comstedt)](https://mc.pp.se/dc/),
  [yabause/kronos docs](https://github.com/Yabause/yabause)

### Prossime candidate (in ordine di sforzo crescente)
1. **MMC1 + APU NES** — completa la console più avanzata del progetto.
2. **Core SM83 Game Boy** — da base L0 a L1: il flusso è identico a quello
   già usato per il NES.
3. **Core Z80 (SMS/GG)** — uno dei due core CPU mancanti (l'altro è il 6507).

Le candidate della precedente roadmap (CHIP-8, Game Boy, Atari 2600,
Master System/Game Gear) sono state aggiunte: vedi le sezioni qui sopra.

Non pianificate: console 3D (N64, PS1, Saturn, 3DS...). Richiedono anni di
lavoro e una base di infrastruttura (timing, shader, GPU) che verrà prima.

## Come aggiungere un nuovo modulo

1. `cargo new --lib crates/emu-<sistema>` e aggiungerlo ai `members` del workspace.
2. Implementare `emu_core::Emulator` partendo dal schema di `emu-gba`:
   `load_rom` valida l'header, `run_frame` esegue e disegna, `Step::Unimplemented`
   ferma tutto al primo opcode mancante.
3. Dimensione del framebuffer corretta fin da `new()` (il front-end la usa
   per la finestra).
4. Test: parser header, prime istruzioni, `load_rom` + `run_frame` senza panic.
5. Registrare l'estensione in `emu-frontend/src/main.rs` (`build_emulator`)
   e aggiornare questa roadmap e il README.

## Ordine di strati consigliato per qualsiasi console

1. Parser cartuccia/ROM + test
2. CPU: registri, reset, prime istruzioni + test
3. Memoria/bus + test
4. CPU completa con suite di test (usare ROM di test della community)
5. Video: framebuffer + un test che verifica qualche pixel
6. Input, poi audio
7. Timing preciso (solo se un gioco lo richiede)
