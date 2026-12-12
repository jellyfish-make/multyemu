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
- ✅ CPU 6502 completa (opcode ufficiali, cicli con penalità)
- ✅ PPU: scroll loopy, background + sprite, sprite-0 hit, vblank/NMI, OAM DMA
- ✅ Controller standard, APU segnaposto
- ⬜ Prossimi strati: mapper 1 (MMC1) e 2 (UxROM) → APU (2 onde quadre,
  triangolo, noise, DMC) → timing PPU dot-by-dot (raster mid-scanline)
- 📚 Riferimenti: [NESdev Wiki](https://www.nesdev.org/wiki/NES_reference_guide)

### GBA — base
- ✅ Header cartuccia con checksum, memoria (EWRAM/IWRAM/VRAM), bus ROM
- ✅ ARM7TDMI: registri + branch ARM (B/BL); si ferma sul primo opcode non implementato
- ⬜ Prossimi strati: istruzioni ARM dati (mov/ldr/str/add/sub) → Thumb →
  BIOS boot → PPU (modalità 0-2) → APU → timer/DMA/IRQ
- 📚 Riferimenti: [GBATEK](https://problemkaputt.de/gbatek.htm),
  [Tonc](https://www.coranac.com/tonc/text/toc.htm)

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
1. **CHIP-8** — macchina virtuale, ~300 righe; il modulo perfetto da usare
   come esempio di riferimento per un modulo completo end-to-end.
2. **Game Boy** — SM83 + MBC + 160x144; benissima documentazione (Pan Docs),
   tanta analogia con il flusso già usato per il NES.
3. **Atari 2600** — 6507 (cugino del 6502) + TIA; il processore è quasi gratis,
   il lavoro vero è il TIA.
4. **Sega Master System / Game Gear** — Z80 + VDP, condividono molto col
   Game Boy (layout tastiera) e col Mega Drive (VDP).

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
