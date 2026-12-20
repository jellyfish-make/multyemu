# Roadmap di multyemu

Principio guida: **strati piccoli e verificabili, una console alla volta**.
Ogni modulo è una crate indipendente che implementa il trait
`emu_core::Emulator`; il front-end lo usa senza conoscerne l'interno.
Una base lasciata a metà deve sempre compilare, avere test verdi e dire
esattamente dove si è fermata (i metodi `Step::Unimplemented` fermano
l'emulazione sul primo opcode non ancora gestito: è il punto di ripartenza).

## Congelamento dei core (da 0.1.1)

Con la 0.1.1 **la lista dei moduli e il perimetro dei core sono congelati**:
non si aggiungono console né gruppi di istruzioni per una versione, se non
nei successivi strati pianificati qui sotto. Le prossime release lavorano su
**compatibilità** (avvicinare ogni core al punto in cui qualcosa gira) e
sull'**app** (front-end: timing, input, presentazione, feed-back del fermo
CPU). I gruppi di istruzioni nuovi tornano in primo piano quando un core è
più avanti nella sua scalata verso L2.

## Stato per console

### NES — il modulo più avanzato
- Completato: Parser iNES, mapper 0 (NROM 16/32KB), mirroring H/V
- Completato: Mapper 2 (UxROM) e 3 (CNROM) con bank switching
- Completato: Mapper 1 (MMC1): caricamento seriale a 5 bit, PRG 32KB / 16KB con banco fisso, CHR 8KB/4KB, mirroring da registro
- Completato: CPU 6502 completa (opcode ufficiali, cicli con penalità)
- Completato: PPU: scroll loopy, background + sprite, sprite-0 hit, vblank/NMI, OAM DMA
- Completato: Controller standard, APU segnaposto
- Prossimi strati: APU (2 onde quadre, triangolo, noise, DMC) →
  timing PPU dot-by-dot (raster mid-scanline)
- Riferimenti: [NESdev Wiki](https://www.nesdev.org/wiki/NES_reference_guide)

### GBA — base
- Completato: Header cartuccia con checksum, memoria (EWRAM/IWRAM/VRAM), bus ROM
- Completato: ARM7TDMI: branch (B/BL), istruzioni dati con immediato e con registro
  shiftato (LSL/LSR/ASR/ROR/RRX, flag incluse), LDR/STR/LDRB/STRB a offset
  immediato e a registro; si ferma sul primo opcode non implementato
- Prossimi strati: moltiplicazioni e halfword transfer → LDM/STM →
  Thumb → BIOS boot → PPU (modalità 0-2) → APU → timer/DMA/IRQ
- Riferimenti: [GBATEK](https://problemkaputt.de/gbatek.htm),
  [Tonc](https://www.coranac.com/tonc/text/toc.htm)

### CHIP-8 — completa, modulo di riferimento
- Completato: Tutti gli opcode, timer audio/ritardo, beep
- Completato: Display 64×32, keypad a 2 giocatori (mappato sulla tastiera nel front-end)
- Completato: Quirk originali COSMAC: sprite che riavvolgono ai bordi, shift 8XY6/8XYE da VY, FX55/FX65 avanzano I; CPU ferma segnalata via `halted()`
- Completato: 17 test; è l'esempio end-to-end da copiare per i nuovi moduli
- Prossimi strati: Problemi noti (modulo in pausa): glitch residui segnalati dal collaudo su
  BRIX e Matopeli; diagnosi pianificata con la suite di test Timendus quando
  si tornerà sul modulo
- Riferimenti: [Cowgod's Chip-8 Reference](http://devernay.free.fr/hackman/c8.html)

### Game Boy / Color — base L1
- Completato: Parser header (logo Nintendo, checksum, titolo), rilevamento MBC
- Completato: Core SM83 completo (istruzioni di base + CB, DAA, HALT con
  halt-bug, sequenza di ritardo di EI, servizio interrupt a 20 T-cycles)
- Completato: PPU DMG a scanline (BG, window, sprite con priorita DMG,
  interrupt VBlank/STAT/LYC, palette 4 tonalita)
- Completato: MBC1 attivo (banking ROM, RAM, banking mode); MBC2/3/5
  rilevate ma banking non ancora implementato
- Completato: Bus memoria, timer, joypad, OAM DMA, avvio post-boot a $0100
- Prossimi strati: APU audio → MBC2/3/5 attive → CGB (doppia velocita, palette)
- Riferimenti: [Pan Docs](https://gbdev.io/pandocs/)

### Atari 2600 — base L0
- Completato: Rilevamento schema di bank switching (2K/4K/F8/F6/F4)
- Completato: Struttura TIA + RIOT (RAM 128 byte); si ferma sul primo opcode non gestito
- Prossimi strati: 6507 (quasi un 6502: riutilizzo) → TIA reale (WSYNC,
  HMOVE, collisioni, sprite) → audio → profili per gioco (sticky)
- Riferimenti: [Stella Programmer's Guide](https://problemkaputt.de/2600.htm)

### Master System / Game Gear — base L0
- Completato: Header TMR SEGA (con/eccezioni), rilevamento regionale, GameGear 160×144
- Completato: Core Z80 completo: opcode base + CB + ED (blocchi inclusi) + DD/FD
  (IX/IY; i registri metà-alti IXH/IXL non sono esposti), interrupt IM 0/1/2 e NMI
- Completato: Mappa memoria: 8 KB RAM (con mirror $E000+), mapper Sega a 3 banchi
  da 16 KB ($FFFD-$FFFF), porte joypad $DC/$DD (attivo basso)
- Prossimi strati: VDP (modalità 4) → PSG SN76489 → paletta GG
- Riferimenti: [SMS Power! docs](https://www.smspower.org/Development/Docs)

### PC Engine / TurboGrafx-16 — base L0
- Completato: Rilevamento HuCard (titolo ASCII a $0036)
- Completato: Registro HuC6280 (derivato 6502: molto si impara dal modulo NES) con MPR
- Prossimi strati: core HuC6280 → VDC/VCE (BG + sprite) → PSG → timer →
  CD-ROM² add-on (Super CD, Arcade Card)
- Riferimenti: [PCE Documentation (David Michel)](https://www.zeograd.com/genesis.php),
  [Turboblog / mednafen docs](https://mednafen.github.io/documentation/)

### Atari 7800 — base L0
- Completato: Header "ATARI7800" (titolo, tipo cartuccia), ROM headerless accettata
- Completato: Registro Sally (6502C) + stub MARIA e RIOT (RAM 4 KB)
- Prossimi strati: core 6502 riusato da emu-nes → MARIA (display list,
  DMA sprite) → audio TIA → profili per gioco
- Riferimenti: [7800 Software Guide (GCC)](https://atariage.com/7800/archives/7800_soft.html),
  [A7800/MAME docs](https://docs.mamedev.org/)

### Neo Geo Pocket / Color — base L0
- Completato: Header SNK (licenza a $0024, titolo a $0040), un solo core per NGP e NGPC
- Completato: Registro TLCS-900H (viste 8/16/32 bit)
- Prossimi strati: core TLCS-900H → VDC (160×152) → Z80 audio → paletta
  NGPC → controller a "palla" analogica
- Riferimenti: [NGP docs (flavor)](https://www.ngpcdev.com/),
  [MAME neopop source](https://github.com/mamedev/mame)

### SNES — base
- Completato: Rilevamento LoROM/HiROM con verifica checksum, registro titolo
- Completato: 65816: subset in modalità emulazione (LDA/STA immediato/pagina-zero/
  assoluto, INX/DEX, JMP, BRA) con flag N/Z; si ferma sul primo opcode non gestito
- Prossimi strati: più addressing 65816 → switch nativo (CLC/XCE) →
  registri 16-bit → PPU BG modes 0-2 → sprite → APU/DSP (S-SMP) → DMA
- Riferimenti: [SNESdev Wiki](https://snes.nesdev.org/),
  [Fullsnes](https://problemkaputt.de/fullsnes.htm)

### Mega Drive / Genesis — base L0 (core)
- Completato: Header ROM SEGA (nomi, regione, checksum), vettori 68000 (SSP/PC)
- Completato: Core 68000 base: MOVE/MOVEA/MOVEQ, ADD/SUB (con ADDA/SUBA/
  ADDQ/SUBQ/ADDI/SUBI), CMP/CMPA/CMPI, EOR, Bcc/BSR, LEA, JMP, JSR, RTS,
  NOP, CLR, NOT, TST con i modi di indirizzamento comuni (Dn/An, (An),
  (An)+, -(An), scostamento, assoluto corto/lungo, PC-relativo, immediato)
- Completato: Mappa memoria base (ROM specchiata in $000000-$3FFFFF, work
  RAM da 64 KB in $FF0000) e budget di ~127840 cicli per frame
- Prossimi strati: piu istruzioni 68000 (shift/rotazioni, EXG, MOVEM,
  divisioni) → VDP (modalita H32/H40, layer A/B) → PSG + YM2612 →
  porte controller
- Riferimenti: [MD docs su Sega Retro](https://segaretro.org/),
  [SGDK docs](https://github.com/Stephane-D/SGDK)

### Dreamcast — base L0 (la preferita del fondatore)
- Completato: Header IP.BIN (magic, regioni, prodotto, boot file, titolo, maker)
- Completato: SH-4: registro + entry point $8C008000 + prime istruzioni (MOV #imm,
  ADD reg/imm, MOV.L store/load); si ferma sulla prima istruzione non gestita
- Prossimi strati: immagini disco (GDI/CDI/CHD, de-scrambling) → SH-4
  (branch + delay slot) → AICA (audio) → PowerVR2 (TA + tile renderer)
- Riferimenti: [Dreamcast programming (Marcus Comstedt)](https://mc.pp.se/dc/),
  [yabause/kronos docs](https://github.com/Yabause/yabause)

### Prossime candidate (in ordine di sforzo crescente)
1. **MMC1 + APU NES** — completa la console più avanzata del progetto.
2. **Core SM83 Game Boy** — da base L0 a L1: il flusso è identico a quello
   già usato per il NES.
3. **Core 6507 (Atari 2600)** — l'ultimo core CPU mancante.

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
