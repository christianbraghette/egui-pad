# egui-pad — Piano di sviluppo

## Obiettivo

Rendere qualsiasi interfaccia **egui** utilizzabile allo stesso modo con mouse,
touch, tastiera e **gamepad**, senza che chi scrive l'interfaccia debba
preoccuparsi del dispositivo. Si scrive l'UI una volta sola; `egui-pad` traduce
gli input in azioni semantiche e le consegna a egui.

Target: desktop (Windows, macOS, Linux), web, Linux embedded (handheld, kiosk,
TV box). Android e iOS sono **fuori scope**: Android gestisce già il focus in
modo nativo e su entrambi egui è ancora debole.

## Cosa fa già egui 0.38 (verificato sui sorgenti)

| Funzione | Dove | Note |
|---|---|---|
| Navigazione spaziale con le frecce | `memory/mod.rs`, `FocusDirection::{Up,Down,Left,Right}` | Cerca il widget più vicino in un cono di ±45° |
| Tab / Shift+Tab | idem | Se nessun widget ha il focus, Tab dà il focus al primo e Shift+Tab all'ultimo |
| Invio / Spazio = click sul widget con il focus | `context.rs` (`FAKE_PRIMARY_CLICKED`) | Funziona su tutto ciò che reagisce al click |
| Slider con le frecce | `widgets/slider_core.rs` | Blocca le frecce del suo asse; le altre spostano il focus |
| Scroll verso un widget | evento AccessKit `ScrollIntoView` | AccessKit è sempre compilato in egui 0.38 |
| Hook sull'input in eframe | `App::raw_input_hook` | Permette di modificare `RawInput` prima di ogni frame |

### Limiti di egui che `egui-pad` corregge

1. **Senza focus le frecce non fanno nulla**: la ricerca spaziale parte dal
   widget con il focus, quindi la prima pressione della freccia viene persa.
2. **Escape toglie il focus**: per un utente con gamepad significa "perdersi".
   Per questo `Back` **non** viene tradotto in Escape, ma esposto all'app.
3. **Il focus non fa scorrere la vista**: con la tastiera si può finire su un
   widget fuori dallo schermo dentro una `ScrollArea`.
4. **Nessun supporto gamepad**.
5. **La navigazione spaziale salta tra le righe**: il cono di ±45° con
   punteggio distanza/angolo preferisce un widget vicino della riga sotto al
   successivo della stessa riga (un pulsante disattivato in mezzo basta), e
   da fine riga salta a blocchi lontani. `egui-pad` la sostituisce
   (`src/spatial.rs`).
6. **eframe non si ridisegna per il gamepad**: gli eventi del controller non
   svegliano il loop, quindi serve un repaint periodico quando c'è un gamepad
   collegato.

## Architettura

```
            gilrs (gamepad)        tastiera / mouse / touch (già in egui)
                  │                              │
                  ▼                              │
   ┌───────────────────────────┐                 │
   │ core (nessuna dipendenza) │                 │
   │  Action, Direction        │                 │
   │  DirectionalRepeat        │                 │
   │  stick → direzione        │                 │
   └────────────┬──────────────┘                 │
                ▼                                ▼
   ┌──────────────────────────────────────────────────┐
   │ adattatore egui (ActionInjector)                 │
   │  azioni → eventi egui (frecce, Tab, Invio)       │
   │  focus iniziale, scroll verso il focus, Back     │
   └──────────────────────────────────────────────────┘
                         │  RawInput modificato
                         ▼
                        egui
```

### Moduli

| File | Feature | Contenuto |
|---|---|---|
| `src/action.rs` | — | `Action`, `Direction`: il vocabolario comune |
| `src/repeat.rs` | — | Ripetizione automatica quando si tiene premuta una direzione |
| `src/stick.rs` | — | Conversione stick analogico → direzione, con zona morta e isteresi |
| `src/gamepad.rs` | `gilrs` | `GamepadInput`: legge gilrs e produce `Action`; `Rumble`, la vibrazione che il controller sa fare |
| `src/feedback/mod.rs` | — | Eventi di feedback (`Feedback`, `FeedbackEvent`) e la loro configurazione |
| `src/feedback/tracker.rs` | `egui` | Dall'input e dal focus agli eventi: si segue l'effetto, non il tasto |
| `src/feedback/haptics.rs` | `gilrs` | `Haptics`: quale vibrazione per quale evento |
| `src/spatial.rs` | `egui` | Navigazione spaziale: quale widget per una direzione (regole da TV) |
| `src/navigator.rs` | `egui` | Il bersaglio di una freccia sullo schermo: widget del frame, popup, gruppi di focus |
| `src/egui_adapter.rs` | `egui` | `ActionInjector`: applica le `Action` a egui, politica del focus, ripristino, modali |
| `src/pad.rs` | `egui` (gamepad con `gilrs`) | `EguiPad`: il plugin, integrazione in una riga |

Il core non dipende né da egui né da gilrs: in futuro può alimentare
adattatori per altri framework.

### Azioni semantiche

| Azione | Gamepad (default) | Tastiera | Effetto in egui |
|---|---|---|---|
| `Navigate(dir)` | D-pad, stick sinistro | frecce | freccia (o Tab/Shift+Tab se niente ha il focus) |
| `Next` / `Previous` | RB / LB | Tab / Shift+Tab | Tab / Shift+Tab |
| `Activate` | A (South) | Invio / Spazio | Invio |
| `Back` | B (East) | — | chiude la modifica o i popup; altrimenti `handle(Back)` dell'app |
| `Scroll(dir)` | stick destro | — | richiesta AccessKit `ScrollUp/Down/…` sul widget con il focus |
| `Menu` | Start | — | nessuno: `handle(Menu)` dell'app |
| `View` | Select (View) | — | nessuno: `handle(View)` dell'app |
| `PreviousTab` / `NextTab` | LT / RT | — | nessuno: `handle(…)` dell'app |

Nota sui nomi di gilrs: `LeftTrigger` / `RightTrigger` sono i dorsali
(LB / RB), `LeftTrigger2` / `RightTrigger2` i grilletti analogici (LT / RT),
che gilrs considera premuti oltre il 75% della corsa.

### Uso previsto

`EguiPad` è un **plugin egui** (`egui::plugin::Plugin`, nuovo in egui 0.38):

```rust
// Una volta, all'avvio (es. nel creatore dell'app eframe):
egui_pad::EguiPad::install(&cc.egui_ctx, egui_pad::PadConfig::default());

// Nel codice della UI:
if egui_pad::EguiPad::handle(ui.ctx(), egui_pad::Action::Back) { /* torna indietro */ }
// ... UI normale, nessun codice specifico per il gamepad
```

Il plugin modifica l'input dentro `Context::begin_pass`, quindi funziona con
qualsiasi integrazione (eframe, egui-winit, SDL, macroquad…) senza codice
aggiuntivo. Dal plugin si possono anche chiedere il dispositivo in uso
(`modality`), lo stato del gamepad (`gamepad_connected`) e inviare azioni
proprie (`push_action`).

Nota: un plugin egui deve essere `Send + Sync`, ma gilrs su Windows non è
`Sync`; `GamepadInput` è quindi tenuto in un `Mutex`, a cui si accede solo con
`get_mut` (nessun lock reale).

## Fasi

### Fase 1 — MVP (questa iterazione)

- [x] Ricerca e verifica delle API di egui 0.38, eframe 0.38, gilrs 0.11
- [x] Core: `Action`, `Direction`, `DirectionalRepeat`, conversione stick, con test
- [x] `GamepadInput` su gilrs: mappatura pulsanti configurabile, D-pad + stick
      sinistro, ripetizione, pressioni brevi non perse tra due frame
- [x] `ActionInjector`: traduzione in eventi egui, focus iniziale con la prima
      direzione (anche da tastiera), scroll automatico verso il widget con il
      focus solo quando si naviga da tastiera o gamepad, `Back`
- [x] `EguiPad` come plugin egui: installazione in una riga, repaint periodico
      con gamepad collegato (16 ms) e controllo dei nuovi gamepad (1 s)
- [x] Esempio eframe `examples/demo/`: pulsanti, slider, checkbox, radio,
      lista scorrevole su una seconda schermata, gestione di `Back`
- [x] `cargo test` e `cargo clippy` puliti con ogni combinazione di feature
      (i test dell'adattatore eseguono egui davvero, senza finestra)
- [x] Prova manuale con un controller reale

### Fase 2 — Esperienza d'uso (completata)

- [x] **Focus attivo dall'avvio** per UI pensate per tastiera e gamepad:
      `FocusPolicy::Always` (scorciatoia `PadConfig::directional_first()`).
      Il focus c'è dal primo frame e torna subito quando si perde, ma solo se
      l'utente sta usando tastiera o gamepad: con mouse e touch non si impone.
- [x] **Stick destro** per scorrere la `ScrollArea` che contiene il widget con
      il focus, senza spostare il focus (passi da 100 px, fissati da egui).
- [x] **Focus visibile**: si usa l'evidenziazione di egui così com'è. Un
      anello disegnato da egui-pad è stato provato e scartato (brutto, e si
      sovrapponeva al bordo di egui).
- [x] **Dialoghi modali**: egui esclude già i widget sotto un `Modal`, ma il
      widget che aveva il focus prima dell'apertura lo teneva e la navigazione
      si bloccava. Ora il focus entra nel dialogo e alla chiusura torna al
      widget che l'ha aperto.
- [x] **Ripristino del focus**: si ricordano gli ultimi 32 widget con il focus;
      quando va ridato si torna al più recente ancora sullo schermo (cambio di
      schermata, dialogo chiuso). La pressione che lo ripristina non lo sposta.
- [x] **Configurazione serializzabile** (feature `serde`, campi mancanti presi
      dai default) e **modificabile a runtime** (`EguiPad::set_config`).
- [x] **Rimappatura**: `EguiPad::start_button_capture` cattura il prossimo
      pulsante premuto; `ButtonMap::bind` lo assegna. Schermata di esempio
      nella demo.
- [x] Il plugin funziona anche senza la feature `gilrs` (solo tastiera).
- [x] **Campi di testo come su Android TV**: con tastiera o gamepad un campo
      riceve il focus senza entrare in modifica. Niente cursore e nessuna
      richiesta di input di testo (che può aprire la tastiera a schermo), e
      le frecce continuano a spostare il focus. A / Invio o scrivere entrano in
      modifica; B / Escape o di nuovo A ne escono lasciando il focus sul
      campo (il primo B non arriva all'app). Click e tap entrano subito in
      modifica come in egui. Vale anche per il numero accanto agli slider
      (`DragValue`), che in egui entra in modifica appena riceve il focus.
      `EguiPad::is_editing_text` dice all'app quando mostrare una propria
      tastiera virtuale.
- [x] ~~Stato di modifica visibile~~ (provato e tolto): sfondo da pulsante per
      i campi non in modifica. In egui 0.38 si può fare per singolo campo solo
      sostituendo il fornitore di stile dei `TextEdit` (API sperimentale),
      che rimpiazzerebbe anche un eventuale tema dell'app. Si è scelto di non
      toccare l'aspetto: i campi restano come in egui. Da riprendere se egui
      offrirà un modo per cambiare solo i colori.

Limiti noti:

- Il ripristino usa gli `Id` di egui. Gli id automatici dipendono dalla
  posizione nella UI: due schermate diverse possono riusarli. Con
  `ui.push_id("schermata", …)` per ogni schermata il ripristino è preciso.
- La tastiera a schermo del sistema operativo non è garantita su desktop:
  egui-pad la lascia chiedere solo durante la modifica, ma se compare dipende
  dal sistema (su Windows di solito solo in modalità tablet). Per un'app da
  usare col gamepad serve una tastiera virtuale propria (fase 4).
- Un `DragValue` mai modificato prima viene riconosciuto come campo di testo
  solo dal secondo frame in cui ha il focus: per un frame può comparire il
  cursore (la richiesta di input di testo viene comunque bloccata).
- Durante la cattura di un pulsante il gamepad non fa altro: per annullare
  serve un'azione da mouse o tastiera (o un timeout gestito dall'app).

### Fase 3 — Estensione

- [x] **Web**: la libreria compila per `wasm32-unknown-unknown` (il tempo
      arriva da egui, nessun `Instant`). La demo gira anche nel browser
      (`web/index.html`, istruzioni in `web/README.md`). Nel browser il
      gamepad compare solo dopo la prima pressione di un tasto (regola della
      Gamepad API).
- [ ] Prova manuale della demo web con un controller reale
- [x] **Vibrazione**: `Rumble` (motore forte e debole, durata) ed
      `EguiPad::rumble` per l'app. Vibra il gamepad usato per ultimo. Non
      disponibile sul web (gilrs non la supporta su wasm) e su gamepad senza
      force feedback: `rumble` restituisce `false`. gilrs lavora a passi da
      50 ms e suonava ogni effetto due passi in più (60 ms diventavano
      200 ms): egui-pad lo compensa con una pausa silenziosa dopo l'effetto,
      verificata da un test che simula lo scheduler di gilrs.
- [x] **Feedback aptico** (`FeedbackConfig::haptics`, spento di default,
      acceso nella demo): la vibrazione segue l'effetto, non il tasto. Lo
      spostamento vibra solo se il focus si è mosso davvero (al bordo no),
      controllato all'inizio del frame dopo, quando egui l'ha applicato;
      Activate solo se un widget aveva il focus. Durate di default: 1 passo
      per lo spostamento, 1 per i passi ripetuti tenendo premuta una
      direzione (corti per non fondersi in un ronzio), 3 per Activate, 2 per
      Back;
      motore debole al 70%. Ognuna configurabile o disattivabile. La tastiera
      non fa vibrare.
      I grilletti con vibrazione del controller Xbox non sono raggiungibili da
      gilrs: si è scelto di restare multipiattaforma.
- [ ] Prova manuale della vibrazione con un controller reale
- [x] **Eventi di feedback per i suoni**: egui non ha suoni. egui-pad
      espone `EguiPad::feedback` (spostato, ripetuto, attivato, indietro;
      poi anche Menu, View, scheda precedente / successiva), con
      la sorgente (gamepad o tastiera). Stessa logica del feedback aptico, che
      ora li usa: si segue l'effetto, non il tasto. Per la tastiera: frecce e
      Tab (con la ripetizione del sistema), Invio e Spazio (non mentre si
      scrive in un campo), Escape. Configurabile per sorgente e per evento
      (`PadConfig::feedback`, tutto acceso di default: gli eventi non fanno
      nulla finché l'app non li legge). La riproduzione dei suoni resta
      all'app: si è scelto di non includere una libreria audio.
- [x] **Azioni per l'app**: `Menu` (Start), `View` (Select),
      `PreviousTab` / `NextTab` (LT / RT). egui-pad non dà loro nessun
      comportamento: l'app le gestisce con `EguiPad::handle`, come Back. Rimappabili come le altre (`ButtonMap::BINDABLE`).
      Sulla tastiera (`KeyMap`, configurabile, qualunque azione su tasto e
      modificatori): Alt + Sinistra / Destra per le schede, Alt + Su / Giù per
      lo scroll, Alt + Shift + Sinistra / Destra per lo scroll laterale.
      Alt e non Ctrl: Ctrl + frecce sono di macOS (Spaces, Mission Control),
      Ctrl + Alt + frecce dei workspace su molti desktop Linux e di AltGr su
      Windows. Le scorciatoie non valgono mentre si modifica un campo (lì Alt
      o Ctrl + frecce spostano il cursore di una parola); tenerle premute
      ripete solo lo scroll. Nella demo: LT / RT cambiano schermata, Start apre un
      menu, Select mostra la guida ai comandi.
- [x] **Demo con tutti i widget**: schermata Widgets (pulsanti, toggle,
      radio, combo box, slider orizzontali / verticali / a passi, numeri,
      campi di testo anche multi-riga e password, menu con sottomenu, colore,
      griglia, striscia a scorrimento orizzontale, sezioni richiudibili,
      sezione disattivata, finestra flottante) e barra delle schede. Due test
      la percorrono con Next e con le frecce: nessun widget blocca il focus (lo
      slider verticale tiene Su / Giù per scelta di egui: si esce con
      Sinistra / Destra).
- [x] **Navigazione spaziale riscritta** (`src/spatial.rs`), con le regole
      delle interfacce TV (come `FocusFinder` di Android): un candidato deve
      stare nella direzione; Sinistra / Destra restano sulla riga
      (sovrapposizione verticale), saltano i disattivati e a fine riga non
      si muovono, scegliendo il più vicino (distanza lungo la direzione pesata
      13 volte quella laterale); Su / Giù vanno alla riga successiva (i
      widget alla stessa altezza del più vicino nella direzione) e lì
      scelgono quello in linea, altrimenti il più vicino di lato: un widget
      in linea due righe più in là non batte mai la riga successiva (da High
      in su si va a Subtitles, non al numero del volume). egui-pad
      annulla lo spostamento di egui in `begin_pass` e sposta il focus in
      `end_pass`, quando si sa se il widget ha usato la freccia (lo slider
      la consuma). Popup: con un popup aperto la ricerca resta nel popup, e
      ci entra dal widget che l'ha aperto.
- [x] **Back chiude i popup** (combo, menu, colore) e ridà il focus al
      widget che li ha aperti; all'app arriva solo se non c'era nulla da
      chiudere.
- [x] Test nella demo con i widget riconosciuti per etichetta
      (`examples/demo/harness.rs`): i casi segnalati (da Medium in giù, il
      pulsante disattivato, da Cherry in giù, l'uscita dallo slider
      verticale), griglia, popup, e un giro di tutta la schermata con le
      frecce.
- [x] **Feedback anche per Start, Select, LT e RT**: eventi `Menu`, `View`,
      `PreviousTab`, `NextTab` (anche da Alt + Sinistra / Destra), filtrabili
      (`menu`, `view`, `tabs`) e con vibrazione (`Haptics::menu`, `view`,
      `tab`, 2 passi di default). Come gli altri seguono l'effetto: l'app
      gestisce l'azione con `EguiPad::handle`, che restituisce `true` una
      volta sola e dà il feedback (al frame dopo, come per gli spostamenti);
      se nessuno la gestisce (LT senza schede, Back nella schermata
      principale) non c'è feedback. Vale anche per Back quando arriva
      all'app; se chiude una modifica o un popup il feedback è immediato.
      `EguiPad::pressed` e `EguiPad::back_pressed` sono stati tolti:
      `handle` li sostituisce.
- [x] **Gli slider tengono il focus**: in egui 0.38 non consumano le frecce
      ma le bloccano con un filtro sul focus, che non si può leggere.
      egui-pad li riconosce da come egui li disegna (sente il trascinamento
      ma non il click, più lungo lungo il suo asse) e non sposta il focus
      con le frecce del loro asse. Un widget alto accanto (lo slider
      verticale) non conta più come "sotto": un candidato deve avere
      entrambi i bordi oltre quelli del widget di partenza.
- [x] **Suoni nella demo** (`examples/demo/sounds.rs`): un tono sintetizzato
      per ogni evento di feedback, con rodio sul desktop e Web Audio nel
      browser (dove partono solo dopo un click o un tasto). Interruttore
      nella schermata Controls.
- [x] **Fine riga**: LF ovunque, fissato da `.gitattributes`,
      `rustfmt.toml` ed `.editorconfig`.
- [ ] Prova manuale della nuova navigazione e dei suoni
- [x] **Widget custom e layout**: `EguiPad::set_focus_lock_filter` per i
      widget custom che usano le frecce (imposta il filtro di egui e lo dice
      a egui-pad, che quello di egui non lo può leggere). Schermata Custom
      nella demo: manopola e stelle disegnate a mano, tessere a capo,
      sidebar con contenuto, colonne masonry, layout da destra a sinistra e
      centrato, con test. Ne sono uscite due regole: nella riga o colonna
      successiva vince il widget più in linea (sovrapposizione maggiore,
      poi il più vicino, poi l'ordine di lettura) invece del centro più
      vicino; e la direzione opposta subito dopo uno spostamento torna da
      dove si è venuti.
- [x] **Gruppi di focus** (`EguiPad::group(ui, id, |ui| …)`, logica in
      `src/navigator.rs`): le frecce si muovono prima dentro il gruppo; se
      lì non c'è niente ne escono, e il gruppo si muove come un blocco (la
      sua area è il punto di partenza, ogni altro gruppo è un solo
      bersaglio). Entrando in un gruppo il focus torna sul widget che lo
      aveva l'ultima volta, altrimenti sul più vicino. Non cambiano il
      layout (registrano i widget aggiunti nella closure) e si possono
      annidare. Risolvono la sidebar: da un messaggio più in basso di tutte
      le cartelle Sinistra arriva alla sidebar, e dall'ultima cartella Giù
      va alla sezione dopo invece che al messaggio accanto.
- [ ] Adattatori per altri framework sopra lo stesso core: rimandati finché
      non serve un framework preciso. Il core (`Action`, ripetizione, stick)
      e `GamepadInput` sono già indipendenti da egui.

### Fase 4 — Tastiera virtuale

- Tastiera virtuale navigabile col gamepad, mostrata quando `is_editing_text`

## Decisioni prese

- **Estendere egui invece di scrivere un framework**: il valore sta nel layer
  di input, non nel rendering o nel layout.
- **Eventi tastiera sintetici invece di API interne**: `egui-pad` inserisce
  frecce, Tab e Invio in `RawInput`. Così si appoggia al comportamento
  pubblico di egui e funziona con qualsiasi integrazione.
- **`Back` non diventa Escape**: Escape in egui toglie il focus.
- **Navigazione spaziale nostra, non di egui**: le frecce arrivano comunque
  a egui (gli slider le usano), ma lo spostamento di egui si annulla e il
  bersaglio si sceglie a fine frame con la lista pubblica dei widget
  (`WidgetRects`), negli stessi tempi in cui egui sposterebbe il suo.
- **Il focus si dà dentro il frame, non con eventi**: ripristino e primo
  focus avvengono in `on_begin_pass`, dopo che egui ha letto le frecce. Così
  si può annullare lo spostamento (`move_focus(None)`) e si vede già il nuovo
  `top_modal_layer` del frame. Chi usa `ActionInjector` senza il plugin deve
  chiamare `begin_pass` all'inizio di ogni frame.
- **Campo con focus non in modifica**: il cursore si nasconde azzerandone il
  tratto nello stile (ripristinato all'ingresso in modifica). Non si può
  dire a egui che la finestra non è attiva: `Response::has_focus` lo
  controlla e il campo perderebbe la sua evidenziazione di focus.
- **Scroll tramite AccessKit**: egui gestisce le richieste AccessKit per ogni
  widget, anche senza screen reader. Mirandole al widget con il focus si fa
  scorrere esattamente l'area che lo contiene.
- **Più navigazioni nello stesso frame**: egui ne applica solo l'ultima. Con
  una ripetizione ogni 80 ms e frame da ~16 ms non è un problema pratico.
