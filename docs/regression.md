# Tests: what is covered, and what is not

Every feature, and every bug that was fixed, has a row here with the tests
that would fail if it broke. A new test goes in with a row: the test
`doccheck::every_test_is_in_the_document` fails when a `#[test]` in the
source is not named in this file.

```
cargo test --workspace                                  # everything but the integration tests: about 20 s
cargo test --workspace -- --ignored --test-threads=1    # the integration tests (real shells; need Git Bash): about 2 min
cargo clippy --workspace --all-targets                  # must report nothing
cargo check --workspace --all-targets --target x86_64-unknown-linux-gnu   # compiles for Linux, without a warning
cargo check --workspace --all-targets --target aarch64-apple-darwin       # and for macOS
```

(The last two need the targets: `rustup target add x86_64-unknown-linux-gnu aarch64-apple-darwin`. They check that what is specific to one system is built only there; they do not run anything.)

## The kinds of test

| Kind | What it is | Where |
|---|---|---|
| Unit | One function or type at a time: the terminal's parser and grid, markdown layout, search, file operations, key names… | `mod tests` in each file |
| Screen | The whole app without a window: the frame the window runs (`App::frame`), fed clicks, drags and keys, checked by the app's state and by what it drew (texts and their places) | `src/regress.rs` with `src/testkit.rs`, and a few in `app.rs`, `ui_panels.rs`, `ui_term.rs`, `transfer.rs` |
| Pixel | Screen tests that look at the picture: the frame is filled in as an image (`src/shot.rs`), no window or GPU needed, and colours are checked (a logo's eyes, lines that must join) | in `src/regress.rs`: the logo, Display test, box drawing |
| Integration | Real shells and the remote agent end to end: integration scripts sent in memory, prompts and command blocks recognised, the agent fed through stdin | `host::loopback::*`, ignored by default |
| Measurement | Not pass or fail: frame times in heavy situations (`regress::frame_times`), eighteen screens as pictures to compare two versions (`scenes::scenes`) | run by hand, see Tools below |

## In numbers

<!-- numbers:begin -->
Measured 2026-11-14 at commit 2f4e62e by `python tools/testdoc.py` (it rewrites this part).

**How many tests**

| Kind | the app | weft-core | weft-draw | together |
|---|--:|--:|--:|--:|
| Unit | 59 | 64 | 31 | 154 |
| Screen (the whole app, no window) | 64 | 0 | 0 | 64 |
| Integration (real shells, the agent; run with `--ignored`) | 1 | 13 | 1 | 15 |
| **All** | 124 | 77 | 32 | **233** |

**How much of the code they run** (lines run / lines there are; test code itself left out)

| Crate | lines | unit | screen | integration | all together |
|---|--:|--:|--:|--:|--:|
| weft (the app) | 11320 | 33 % | 71 % | 1 % | 83 % |
| weft-core | 4476 | 75 % | 43 % | 28 % | 88 % |
| weft-draw | 2238 | 82 % | 49 % | 7 % | 93 % |
| **everything** | 18034 | **50 %** | **61 %** | **8 %** | **85 %** |

By file (all kinds together), least covered first:

| File | lines | run | not run |
|---|--:|--:|--:|
| `src/main.rs` | 135 | 2 % | 132 |
| `src/x11.rs` | 49 | 47 % | 26 |
| `src/restart.rs` | 61 | 48 % | 32 |
| `src/mermaid.rs` | 326 | 54 % | 151 |
| `src/media.rs` | 254 | 59 % | 104 |
| `src/serial_ui.rs` | 174 | 65 % | 61 |
| `src/transfer.rs` | 509 | 79 % | 106 |
| `src/ui_term.rs` | 2005 | 83 % | 337 |
| `crates/weft-core/src/pty.rs` | 375 | 84 % | 61 |
| `crates/weft-core/src/term.rs` | 1590 | 84 % | 253 |
| `src/ui_panels.rs` | 4334 | 86 % | 603 |
| `src/app.rs` | 2149 | 86 % | 294 |
| `src/widgets.rs` | 412 | 87 % | 55 |
| `crates/weft-draw/src/theme.rs` | 441 | 88 % | 52 |
| `crates/weft-core/src/host.rs` | 1613 | 88 % | 189 |
| `src/confirm.rs` | 233 | 88 % | 27 |
| `src/copymode.rs` | 211 | 89 % | 24 |
| `crates/weft-draw/src/highlight.rs` | 428 | 91 % | 40 |
| `src/fileops.rs` | 179 | 93 % | 13 |
| `crates/weft-draw/src/md.rs` | 960 | 94 % | 62 |
| `crates/weft-core/src/find.rs` | 186 | 95 % | 10 |
| `crates/weft-core/src/secret.rs` | 274 | 95 % | 14 |
| `crates/weft-draw/src/icons.rs` | 183 | 95 % | 9 |
| `crates/weft-core/src/records.rs` | 257 | 96 % | 9 |
| `crates/weft-core/src/editfind.rs` | 181 | 97 % | 6 |
| `crates/weft-draw/src/keys.rs` | 112 | 98 % | 2 |
| `src/doccheck.rs` | 59 | 98 % | 1 |
| `crates/weft-draw/src/fontfix.rs` | 114 | 99 % | 1 |
| `src/display_test.rs` | 149 | 100 % | 0 |
| `src/frame.rs` | 61 | 100 % | 0 |
| `src/version.rs` | 20 | 100 % | 0 |
<!-- numbers:end -->

What the numbers don't show:

- **A line that ran is not a line that was checked.** Coverage says the tests went through the code; whether they would notice it going wrong is what the tables below are for (each row names the test that fails).
- **UI code is covered by the screen tests almost alone.** `ui_panels.rs` and `ui_term.rs` are drawn by the tests, but many branches are a menu entry or a state seen only with a real host; those show as lines not run.
- **Nothing here runs on Linux or macOS.** The code for them (ptys, signals, paths) is compiled out on Windows and is not in these numbers at all.
- **Pictures are checked where a test looks, not everywhere.** The pixel tests assert on a logo, blocks, columns and box lines; the rest of a screen is compared only when the scenes of two versions are diffed by hand.

## Terminal

| What | Test |
|---|---|
| Output, wrapping, scrollback, absolute lines | `term::tests::prints_wraps_and_scrolls_into_history`, `clear_screen_keeps_absolute_lines` |
| Colours and attributes (SGR); the alternate screen; cursor reports | `term::tests::sgr_colors`, `alt_screen_keeps_primary`, `dsr_reply_and_token` |
| Hangul two cells; never split at a row end | `term::tests::hangul_is_two_cells_wide`, `reflow_never_splits_a_wide_char` |
| Letters and the marks after them (Hangul as macOS writes names, accents) make one character in the grid; a mark with nothing to go on is left out | `term::tests::decomposed_letters_are_put_together` |
| Text shown with marks put on their letters (Hangul and kana as a Mac writes them, accents), a character at a time with the given ones it stands for | `tests::decomposed_text_is_shown_composed` |
| Text already composed, of every script (CJK, Arabic, Hebrew, Devanagari, Thai, Vietnamese, emoji with joiners, compatibility characters), is left exactly as it is | `tests::composed_text_of_every_script_is_left_alone` |
| Names from a Mac show as syllables in the Files tree and path, the terminal's tab, the editor's tab and path and the filter's results; the file opens by its own name | `regress::names_from_a_mac_show_as_syllables` |
| Resize reflows, blocks move with lines | `term::tests::narrowing_then_widening_restores_the_prompt`, `reflow_moves_blocks_with_their_lines`, `resize_shrink_pushes_to_history` |
| Wider under ConPTY (Windows): the lines that were on the screen stay on it, as ConPTY paints them again, so blocks' marks stay on their lines; a real PowerShell made narrower, wider, taller and shorter (ignored: run by hand) | `term::tests::a_wider_screen_under_conpty_keeps_its_first_line`, `host::tests::powershell_blocks_stay_on_their_lines_through_resizes` |
| Scrollback stores no trailing blanks (memory) | `term::tests::scrollback_keeps_no_trailing_blanks` |
| OSC 133 blocks; guessed without it | `term::tests::osc133_blocks_capture_command_and_exit`, `term::guess_tests::*` |
| OSC 7 / 9;9 directory, OSC 7777 events, OSC 52 | `term::tests::osc7777_base64_event_and_osc7`, `osc_9_9_is_the_current_directory`, `clipboard_support_is_reported`, `a_clipboard_write_is_taken` |
| A program asking for the clipboard (OSC 52 "?") is asked of the user first: Enter gives it what is copied (OSC 52, ended as asked), Esc an empty answer, neither key reaching the terminal; a second ask meanwhile and a clipboard that never comes get an empty answer | `regress::a_clipboard_read_is_asked_first`, `clipread::tests::the_answer_ends_as_the_ask_did` |
| Leading space keeps a command out of history | `term::tests::leading_space_makes_a_command_private` |
| Plain escapes: save and restore the cursor, index, next line, reverse index (the lines move down at the top, in a region only its lines), CSI T, the line drawing set, reset | `term::tests::plain_escapes_move_the_cursor_and_the_lines` |
| The word under the pointer: up to a space, quote or bracket, without the full stop or colon after it; Hangul by either cell; nothing on a space | `term::tests::the_word_under_the_pointer` |
| The empty space right of a scrollback line is not its last word (a Ctrl+click there opened the path the line ended with) | `term::tests::the_word_under_the_pointer` |
| Synchronized output (DEC 2026), DECRQM | `term::sync_tests::*` |
| Typing flicker: output drawn 4 ms later | none (timing; the 2026 part is tested) |
| Selection modes (char, word, line, block); words and paths under the pointer | `ui_term::tests::selection_modes`, `tokens` |
| Copy mode keys; Ctrl+Shift+X (arrives as Cut) | `copymode::tests::*`, `keys::tests::clipboard_events_find_their_bindings`, `regress::copy_mode_key_arrives_as_cut` |
| Korean IME (composition, Enter, Backspace) | `ui_term::tests::text_during_composition_follows_the_commit`, `enter_during_composition_is_sent_once_after_the_syllable`, `hangul_backspace_edits_the_syllable_not_the_app`, `ime_position_is_never_missing_and_frozen_while_composing` |
| Folds | `ui_term::tests::folds_collapse_rows` |
| Pane split junctions; zoom | `ui_term::tests::junction_where_three_panes_meet`, `zoom_shows_only_active_pane_full_size` |
| Drag a pane header to move it | `ui_term::tests::dragging_a_pane_header_moves_the_pane`, `app::layout::node_tests::*` |
| Windows: terminals run on Windows' own console host, or a conpty.dll the setting names or that is beside weft.exe; never one found on PATH; About and Display test say which | `pty::tests::the_console_host_is_the_settings_or_the_one_beside_or_windows_own`, `terminals_run_on_windows_own_console_host_by_default`, `regress::the_version_is_shown` |
| A closed terminal's console host goes too (it stayed for good, using a core) | `pty::tests::a_dropped_terminal_is_closed_before_the_end`, `cursor_reports_are_told_from_other_input`, `the_first_cursor_report_fits_the_screen_it_was_opened_with` |
| A restart's new weft, started while the terminals are open, holds none of them: they close and their console hosts go while it runs on | `pty::tests::a_process_started_meanwhile_keeps_no_terminal_open` |
| Shell events become widgets in the terminal: table (sort), progress (updated in place), choice (types its number), file list (open, show in Files), a note | `regress::shell_events_become_widgets` |
| Several widgets shown by one program in one go are one below the other (on Windows they were drawn on top of each other: only the last could be seen); each takes its clicks | `regress::widgets_printed_in_one_go_each_get_their_lines`, `app::tests::a_widget_goes_below_one_whose_text_has_not_come` |
| What weft types reaches the program: the composer's line, typing, a paste | `regress::what_weft_types_reaches_the_program` |
| The cursor stays on, in its place, while a program redraws many times a second (hide, draw, show: it was off in four frames of ten, and flickered); one hidden for good goes | `regress::the_cursor_holds_still_while_a_program_redraws` |
| Scrolled back a little, the cursor stays on its line and moves with the text in every frame; it goes when its line leaves the screen (it went at the first line scrolled) | `regress::the_cursor_moves_with_the_text_while_scrolling` |
| Scrolling while a program redraws (spinner above the input line): the cursor is on the input line in every frame (it was missing in 180 of 603) | `regress::the_cursor_holds_still_while_scrolling_during_redraws` |
| Record this terminal: what the program sent (control bytes readable), what was typed, where the cursor was drawn, with times, to data/logs; the status bar says so; again to stop | `regress::recording_a_terminal_writes_its_traffic` |
| The mouse in a terminal: wheel scrolls back and stops at the end; drag selects characters (over lines too), double click a word, triple click a line, Alt+drag a block; a click drops the selection; Ctrl+click opens a path at its line, not a plain word; the menu's Copy selection and Split right | `regress::the_mouse_in_a_terminal` |
| A command block: found from the shell's marks with its exit code; its buttons copy the command, copy the output, fold and unfold, edit in the composer, run again, open the output in the editor; fold all, unfold all, previous and next command, clear scrollback | `regress::a_command_block_has_its_buttons` |
| Folding or unfolding while scrolled back leaves the command where it is (it slid from under the pointer, or off the screen) | `regress::a_command_block_has_its_buttons` |
| Find in scrollback: the newest hit shown as it is typed, Enter up to older ones and Shift+Enter down (Enter went to the oldest first), wrapping, both arrows, Aa for case (turned again: found again), × closes; opened with a selected word, that is looked for; Ctrl+Shift+F with it open takes the field (it closed it), what is in it selected | `regress::find_in_scrollback_steps_through_the_hits` |
| Find: the first Enter after typing goes to the first hit (it went to the second) | `regress::find_in_scrollback_steps_through_the_hits` |
| Serial console: bridge, command, missing port | `host::tests::serial_bridge_and_command`, `regress::serial_tab_explains_a_missing_port` |
| A port of this PC its user may not open (Linux, macOS) opens through the bridge, which says why and asks to open it with sudo in the tab | `regress::a_port_you_may_not_open_asks_for_sudo` |
| X11 forwarding (-Y, DISPLAY, old settings) | `x11::tests::*` |
| Block characters drawn, not from the font (no black band) | `ui_term::tests::blocks_fill_their_cells`, `a_full_block_hides_its_background` |
| Box drawing drawn, not from the font: frames and trees are whole (pixel) | `ui_term::tests::box_drawing_characters_have_their_arms`, `regress::box_drawing_lines_join` |
| Letters stay in their cells in any font | `ui_term::tests::letters_keep_their_cells_in_any_font` |
| A logo, blocks and columns look right in four fonts (pixel) | `regress::the_logo_and_the_grid_look_right_in_every_font` |
| Esc closes composer and scrollback search | `regress::escape_closes_composer_search_and_find` |
| Closing a busy terminal asks | `regress::closing_a_busy_terminal_asks` |

## Shells and hosts

| What | Test |
|---|---|
| The command that starts a remote shell: any argv parser, fits a command line; the bundle of integration scripts | `host::tests::bootstrap_commands_survive_any_argv_parser`, `bootstrap_fits_the_command_line`, `bundle_sections_are_intact` |
| Shell integration end to end (integration): bash with its rc in memory, PowerShell, cmd, nushell, login shells, unknown shells guessed, the agent over stdin, closing a pane is quick, PowerShell's block time and cursor | `host::loopback::*` |

## Terminals held on their host

| What | Test |
|---|---|
| weft closed and started again: the same shell with its text, blocks and folder, recorded once; what is typed and shown there not in the log; closing its tab ends it; the status bar's "tmux" lit, with its version | `held::tests::a_held_terminal_is_there_after_a_restart` |
| The connection lost: said, tried again (not over and over where a password is wanted), what was done meanwhile there, nothing typed meanwhile sent late | `held::tests::a_held_terminal_comes_back_with_its_connection` |
| Several terminals of a host that went: tried once for all, and all come back | `held::tests::a_host_is_tried_once_for_all_its_terminals` |
| Taken by another weft: this one's tab, closed or opened again, leaves it there | `held::tests::a_shell_another_weft_has_is_left_to_it` |
| A chosen shell that does not start, held: the login shell, said | `held::tests::a_chosen_shell_that_does_not_start_when_held` |
| What a program asks its terminal is answered once (tmux answers, but not which modes there are) | `pty::tests::a_held_terminal_answers_only_what_tmux_does_not` |
| "Close weft and end its remote terminals": asked where something runs, ended there, then closed, its tabs with new shells; refused while the host is away; one not ended, or Cancel: weft stays and they go on; closed as usual they go on | `held::tests::weft_closes_and_ends_what_it_holds` |
| Typed while a new terminal is waited for (no tmux there; an agent slow to come: said, and not waited for again): typed into the ordinary one it becomes | `held::tests::typed_while_a_terminal_is_waited_for` |
| Its link to tmux broken: the same shell again, not taken for another weft's; not over and over | `held::tests::a_broken_link_to_a_held_shell_is_made_again` |
| Off, no tmux there, X11 forwarding, or an agent that cannot get in: an ordinary terminal (at once where the agent failed before, the host not tried again), each reason kept once in Notifications; nothing said where it is off; the status bar's "tmux" struck out, with why | `held::tests::a_host_without_tmux_gets_an_ordinary_terminal` |
| Its host restarted: a new shell, said; those left there listed, opened and ended (one, or all that no weft shows by then); the window's tables as wide as it is, whatever it was before | `held::tests::shells_left_on_a_host_are_listed` |
| A window of this weft closed: its shell on a host goes on, a command running in it not asked about; "Closed windows…" opens it again with the same shell (not one shown elsewhere by then), or forgets it and ends the shell (at a second press; the host away: forgotten all the same, the shell left there and said), "Shells…" says it is a closed window's; another weft sees it closed and not open at once; not to be kept (state.json not written): it stays open; closed as it was being opened: let go of; its last tab closed: ended, not kept | `held::tests::a_closed_windows_shells_go_on` |
| The real agent with a real tmux (Linux, macOS, where there is one): several at once, no `$TMUX` in the shell, scrollback, blocks, the same shell, a full screen program and the prompt after it, its session renamed and its window split by hand (typed in still, the other's output not shown, found again, ended with its own shell), the ssh agent forwarded by the connection there is now, ended with its tab | `held::tests::a_terminal_held_by_a_real_tmux` |
| The screen drawn again: scrollback, wrapped lines, colors, cursor, modes, the shell's screen under a full screen program; nonsense from a host | `held::tests::a_held_screen_is_shown_again`, `a_held_full_screen_program_is_shown_again`, `a_held_screen_that_makes_no_sense` |
| Command blocks find their lines again: another width, lines gone off the top, a command that ended or started meanwhile; none on lines not theirs | `term::kept::tests::*` |

## Keys, tabs, palette, dialogs

| What | Test |
|---|---|
| Default keys valid and distinct | `ui_panels::commands::tests::default_keys_are_valid_and_distinct`, `keys::tests::*` |
| Alt+1…9, Ctrl+Tab / Ctrl+Shift+Tab | `regress::tab_keys` |
| The tab keys (Ctrl+Tab, Alt+number, Ctrl+F4, the tab list) act on the panel with the keyboard: an editor's tabs, the side panel's views, the terminal's tabs | `regress::tab_keys_follow_the_focused_panel` |
| A side panel or editor minimizes by its `–` into the status bar (one: a button with its name; more: a list), others take its room, a click brings it back where it was; its toggle or a file opened brings back a kind all minimized; a file goes to the editor on screen; kept with the window | `regress::a_panel_minimizes_into_the_status_bar` |
| The terminal minimizes by its tab bar's `–` or its toggle (never the last panel on screen): the keyboard goes to a panel on screen; the status bar says its active session, its list picks another without showing it, its name brings it back; a new tab, Find from the palette, a path sent to the prompt bring it back; nothing else on screen, it comes back; minimized, the keyboard is not left "the terminal's"; every command seen in the terminal brings it back (Fold all did not), one that is not (the cursor's shape) leaves it minimized | `regress::the_terminal_minimizes_into_the_status_bar` |
| A side panel's tab and an editor's file are the panel's own whoever is drawn or focused: set for the focused one or for another, they stay over the frames; another panel focused, its own tab is what commands see at once; the focused panel closed, the one left keeps the tab or file it showed (it took the closed one's); weft started again, every panel has its tab and file, the first side panel its folder too (it went back to Files, the first editor to the focused one's file) | `regress::a_panels_tab_is_its_own` |
| An editor tab dragged off its strip onto a panel opens a new editor there showing it (the old one goes on to another tab, the new one gets the commands); a side view dragged off opens a new side panel with it; along the strip the side views keep their order; a tab let go in the middle of its own editor does nothing (the editor back on the tab it showed), near its edge splits it | `regress::a_tab_dragged_off_its_strip_opens_a_panel` |
| A lone pane has a title bar too (its title, no zoom or close buttons) | `regress::a_lone_pane_has_a_title_bar` |
| Split panes resize from the keyboard: Alt+Shift+arrow moves the nearest border that way by 5%, stops at 10%/90%, says when there is none, takes other keys, kept with the session; with no split the keys are the shell's | `regress::split_panes_resize_from_the_keyboard` |
| The same host on two ports (`-p 22008`, `-p 22024`) is two profiles, each ssh with its own port; typed again, the same one; an old profile named by the host alone is found by its options | `weft_core::host::tests::one_host_on_two_ports_is_two_profiles` |
| A terminal started with no locale (from the Finder) gets a UTF-8 one (the Mac's, en_US, or C.UTF-8), so `ls` shows Korean names; a set LANG/LC_ALL/LC_CTYPE is left alone | `weft_core::pty::tests::a_terminal_gets_a_utf8_locale_when_none_is_set` |
| Sending the agent to an ssh that already ended is no error: ssh's words become the reason (a Mac showed "Broken pipe" and never asked for the password) | `host::loopback::shipping_to_an_ended_ssh_is_no_error` |
| An agent refused before it is sent: the reason is ssh's "Permission denied", so a password is asked for | `host::loopback::an_agent_refused_before_it_is_sent_says_why` |
| ssh could not start weft as its askpass ("ssh_askpass: posix_spawnp"): that is the reason, with the program path, not the "Permission denied" after it (no "password was rejected", no asking again) | `host::loopback::an_askpass_ssh_could_not_start_is_the_reason` |
| A password ssh could not hand to weft is said once and kept, not asked for again as rejected (weft's reason quoting ssh's "Permission denied") | `app::tests::a_password_ssh_could_not_hand_over_is_not_asked_again` |
| The agent finds Python by the list: a Python under an odd name by a `*` pattern, a Python 2 passed over; none: what was tried and what to do (Git Bash with its own PATH) | `host::loopback::the_agent_finds_python_by_the_list` |
| agent.py and serial.py stay Python 3.6 (Rocky 8's platform-python): grammar and subprocess arguments | `host::tests::remote_python_stays_3_6` |
| "Python on remote hosts…": the list edited a line each, saved to settings and carried by the agent's command; Defaults; nine Esc-closed windows fit the mask | `regress::the_pythons_tried_on_remote_hosts_can_be_listed` |
| A remote host with no Python: the status bar says why with a python… button that opens the list, Files and the editor say why and what to do, nothing waits for good, the terminal works; the reason is one line (it ran over lines and the end was kept) | `regress::a_host_without_python_says_so_where_the_gui_needs_it` |
| Connect keeps a new profile once it has connected (a prompt, or its agent): before, it is used but neither it nor its tab is in settings.json; a try that never connects is gone after a restart; a Host of ~/.ssh/config picked from the list is its name whole | `regress::connect_keeps_a_profile_once_it_connects` |
| Enter in the password dialog is Connect (it did nothing), and the password is the host's | `regress::enter_in_the_password_dialog_connects` |
| A password given in the dialog starts again the host's terminals waiting at ssh's password prompt; one that got in is left alone | `regress::a_password_given_once_serves_the_waiting_terminals` |
| ~/.ssh/config Host names: quoted ones without their quotes (spaces kept), `Host=`, wildcards and negations left out | `host::tests::ssh_config_host_names` |
| A profile weft 0.8.0 named by its host alone though it goes to another port gets its name with the port, everywhere the name is kept (session, files, folders, panels, history), when weft starts; the host typed alone is then its port 22 | `regress::profiles_named_by_0_8_0_get_their_port` |
| Which old profiles are renamed: named as their host, with options, the new name free; not one named by hand or with no options | `host::tests::old_profile_names_get_their_port` |
| ~/.ssh/config Host names: quoted ones without their quotes, `Host=`, wildcards and negations left out | `host::tests::ssh_config_host_names` |
| A serial tab's traffic is logged in data/logs both ways with times; the viewer shows it as text or raw, output/input/both, with or without times, searched, the choices kept, into the editor; "Serial console…" starts on the session's host | `regress::serial_consoles_are_logged_and_read_back` |
| A local port another program has open (Linux /proc, macOS lsof): who has it is listed, Open asks again before joining it; lsof's output read | `regress::a_local_port_in_use_is_named_and_asked_for` |
| A remote console keeps typing only once the port is open: the answer to "open with sudo?" and the sudo password are not kept | `serial_log::tests::typing_before_the_port_opens_is_not_kept` |
| Serial log lines: split where the device ends them and at Enter, in the order they started; raw writes the escapes out | `serial_log::tests::traffic_becomes_lines_both_ways` |
| The remote serial bridge on a pseudo-terminal device: a 64 KB paste reaches it whole, what it sends comes as it sent it, what is typed before Ctrl+] goes, an unplugged device ends it | `host::tests::the_serial_bridge_on_a_device` |
| Who else has a remote port open: the agent finds it for every port in one pass over the processes' open files (one lsof where there is one), the bridge before it opens one; the holder of one port, none for the other | `host::tests::who_holds_a_port_is_found_in_one_pass` |
| Serial log lines made piece by piece are the lines made at once (a growing log); CR alone ends a line, CR CR LF is one end | `serial_log::tests::lines_made_piece_by_piece_are_the_same`, `serial_log::tests::a_cr_alone_ends_a_line` |
| Bytes that are not UTF-8 spoil only themselves in a serial log; a character cut by a read waits for its rest | `serial_log::tests::bad_bytes_spoil_only_themselves` |
| The remote bridge's end cut across reads a byte at a time: none of it logged, the device's text before it whole | `serial_log::tests::the_bridges_end_cut_by_reads_is_not_logged` |
| A serial console opened again keeps its screen with a line between, the modes an app left (mouse, bracketed paste) off; one never opened gets no such line | `regress::a_serial_console_opened_again_keeps_its_screen` |
| The serial log viewer follows a growing log (the line still coming shown whole once it ends, the search applied to what comes); a tab's port with no log today says so; a query that can't be read says why | `regress::the_serial_log_viewer_follows_a_growing_log` |
| A port of this PC open in a tab of this weft is not opened a second time: "Go to that tab"; port names the same however typed (Windows) | `regress::a_port_open_in_this_weft_is_asked_for` |
| A remote port open in a tab, opened again at another speed: a name of its own, the first tab's speed kept; not open any more, the same name at the new speed; an ended serial console says "disconnected", not "process exited" | `regress::a_port_opened_again_at_another_speed_keeps_the_first` |
| A serial console coming back with the session is held, not opened (an opening resets many boards), and opens on Enter | `regress::a_restored_serial_console_waits_to_be_opened` |
| git's porcelain v2: branch, ahead/behind, staged, changed, renamed, conflicted and untracked files (names with spaces); folders with changes; a detached HEAD; a diff's kinds of lines | `git::tests::a_work_trees_state_is_read`, `git::tests::a_diffs_lines_are_told_apart` |
| A path in a work tree relative to its top (Windows' drive paths in any case; a folder that only starts the same is outside) | `gitui::tests::a_path_in_a_work_tree` |
| A folder's place in its work tree (--show-prefix: a link or a junction into it marks right); "not a git repository" told from git failing; an untracked folder marks what is in it; in a hunk "--- x" removed is no header | `git::tests::a_folders_place_and_an_untracked_folder` |
| A conflict's combined diff ("@@@"): a line added or removed on either side coloured so; a merge or a rebase in progress told from the git folder; the git folder read; a submodule and a file added with -N told apart; folders deep down marked at once | `git::tests::a_combined_diff` |
| git's harder cases: another repository in a folder, +'d, taken back (no bare commit staged); a file added with -N discarded is untracked again, its text kept; a merge in progress said, Abort pressed twice backs out; a detached HEAD says its commit; a cherry-pick of two commits stopped at a conflict, resolved, Continue applies the second too | `regress::git_harder_cases` |
| git's diff read (files, renames, new, gone, binary, quoted names, a removed "--- x" line), what changed inside a changed line (words and signs, any language), side-by-side rows; each diff's git arguments and its rows inline, as one line, side by side | `gitdiff::tests::a_diff_is_read`, `gitdiff::tests::within_a_changed_line`, `gitdiff::tests::side_by_side_rows`, `diffview::tests::each_diff_asks_git_for_its_own`, `diffview::tests::rows_for_each_way` |
| A conflict's combined diff ends where its lines do (the next file's header not taken in); a line too long to compare is shown changed whole, at once | `gitdiff::tests::a_combined_diff_and_a_long_line` |
| A file's diff opens in its tab: what changed inside a changed line marked (f(a, b, c) to f(a, dd)), F7 / Shift+F7 the next / previous change (in a terminal F7 is the program's), side by side the old and the new on one row, a changed line as one line; its counts; the choice kept | `regress::a_diff_tab_shows_what_changed_in_a_line` |
| Changed line as one keeps a changed line where its removed line was: six lines made one show the one, then the five gone (not the five first); a run with no pair its removed, then its added | `diffview::tests::a_changed_line_as_one_stays_in_its_place` |
| A work tree's diff tab stages the lines picked alone (click, Shift+click), its other hunk discarded at a second press, the staged diff unstaged by its hunk; the patch built from the lines git printed (CRLF, a last line with no line end, two hunks at once) | `regress::a_diff_tab_stages_unstages_and_discards_lines`, `weft_core::gitdiff::tests::picked_lines_are_staged_unstaged_and_discarded` |
| A patch git would read wrong is not made: a line kept that has no line end with one after it (git joins them), a diff whose text was not UTF-8; a Shift+click run picks whole rows (a pair both its lines) | `weft_core::gitdiff::tests::a_patch_that_git_would_misread_is_none`, `diffview::tests::rows_for_each_way` |
| Amend: ticked, the last commit's message filled in and a warning when it is on its upstream already; unticked, the message typed before back; the last commit made again with a file staged and a new message, one commit still, Amend off after | `regress::amend_changes_the_last_commit` |
| Blame: a file's lines each with its commit (two authors, a line changed here uncommitted), a click on the commit's side shows its change in a tab of its own (the blame kept; on the text nothing), a double-click opens the file; a file outside a work tree opens no tab; porcelain read (a forged header ends it) | `regress::a_blame_tab_shows_each_lines_commit`, `weft_core::gitblame::tests::porcelain_is_read`, `weft_core::gitblame::tests::git_blames_a_file` |
| Conflicts: a file taken as theirs in the Git tab is resolved and staged so, one the other side deleted is deleted; the editor's conflict bar names both sides and puts a block back as both (the file unsaved); blocks read exactly (diff3, CRLF, eight markers, one never ended, the last with no line end) | `regress::conflicts_are_resolved_by_side_and_by_block`, `weft_core::conflict::tests::blocks_are_found_and_resolved`, `weft_core::conflict::tests::diff3_crlf_and_empty_sides`, `weft_core::conflict::tests::markers_must_be_exact` |
| A diff's selection copied as its lines' text (a changed line as one without what went, dragged up or down, header rows left out); found in each side, case not minded | `diffview::tests::selection_copies_text_and_find_finds_each_side` |
| A diff tab finds in its lines (Ctrl+F, n of m, Enter, Esc in the field or the view, the last search again when opened again; the arrows scroll the view, no box pressed); a drag selects one side's text, copied by Ctrl+C and the menu without signs or numbers; a click still picks a line; the middle button's drag moves the view, and with "drag scrolls" the left one does, selecting nothing; with the editor split showing it twice, the find bar is the focused half's and what is typed goes in once (Ctrl+F again selects the last query, typing replaces it); find opened again goes from the selection | `regress::diff_tab_finds_selects_and_copies` |
| Diff tabs: a click in the Git tab shows a file's diff in one preview tab (two files of one name each shown); keep open keeps it, the next click opens another; a file staged whole, its diff follows as staged; the list's keys once clicked in: up shows the file above, Enter opens it, Space unstages it (Shift+Space nothing), Esc lets go | `regress::diff_tabs_preview_keep_and_follow` |
| git's log read (fields apart by control characters, branches and tags, any subject); its graph (a branch and its merge: lanes into and out of each commit, the others passing); each way of finding asks git for its own (message, author, path, content, hash; all branches, those chosen, or the one checked out); the branches and tags read (a remote's HEAD left out) | `gitlog::tests::a_log_is_read`, `gitlog::tests::a_branch_and_its_merge_are_drawn`, `gitlog::tests::finding_asks_git` |
| A search's commits shown apart (no graph), the whole log with its graph | `gitlog_ui::tests::a_search_has_no_graph` |
| The Git tab's History: the log with the branch checked out and a tag, found by its message; a commit clicked shows its changes in a tab and opens under its row told whole (body, author, files: one clicked shows its changes alone; parent link), folded by a click again, its ✕ or ←, opened by →, left open by a double-click (its own tab); its menu makes a branch there (each step waited for, git's words said on failure); the log follows HEAD moving; a name git would take for an option is refused; Esc closes the naming window; the branch menu by keys (its search on opening, Enter ticks, none found said); found as typed (no Enter), the message's words in any order, a path typed whole made the work tree's; content on Enter only | `regress::the_history_finds_and_shows_commits`, `gitlog::tests::a_whole_path_is_the_work_trees` |
| A commit told whole from one `git diff-tree -z --always --raw --numstat`: its parents, author and committer, branches and tags, the message last (a field mark in it the message's), its files with renames and binary ones, a merge's from its first parent only, none changed (under a path) still told; an error or a made-up hash none | `gitlog::tests::a_commit_is_told_whole` |
| A diff's lines as shown: a CRLF file's \r not (a change of the line ending alone said), a minified line cut past 10,000 characters | `gitdiff::tests::a_line_is_shown_as_read` |
| A list's keys (the Changes, the Log): a move from nothing to the first, kept inside; scrolled into view only when out of it | `gitui::tests::a_list_moves_by_its_keys` |
| Each command is in one of the menu's groups, none empty (Look's commands not under Git) | `ui_panels::commands::tests::every_command_has_its_group` |
| weft's git takes a path as it is: discarding b[1].txt leaves b1.txt alone (as a pattern it threw both away), a name starting ":" is a name | `host::tests::git_paths_are_taken_as_they_are` |
| git that ended well while a job it started still holds its stderr answers in a moment, as it was (it waited for that job, then said stopped) | `host::tests::git_answers_when_it_ends` |
| git where the files are: Files marks changes and says the branch and how many; the Git tab shows a diff, stages, commits, discards only when asked twice; an agent's git says the same | `regress::git_changes_are_shown_staged_and_committed` |
| Serial log plain text: escapes left out, backspaces applied, Ctrl keys sent shown as ^C | `serial_log::tests::plain_text_leaves_out_escapes` |
| The serial log writer keeps a character cut in two by a read whole; its file name and title | `serial_log::tests::the_writer_keeps_characters_whole` |
| A serial log view as text, with times and > before what was sent; which way each choice shows | `serial_log::tests::a_view_as_text` |
| Ctrl+Shift+Z is redo in a text field | `ui_panels::commands::tests::redo_key_stays_with_a_text_field` |
| Tab drag reorder; narrow tab rows; tabs too wide share the room (the widest give up first); which tabs a tab's menu closes | `ui_panels::strip::tests::dragged_tab_lands_between_tabs`, `narrow_tab_rows_keep_the_open_tab`, `wide_tabs_give_up_room_first`, `app::terminals::close_tests::*` |
| Palette reopens full height, at the top; nothing typed: by group under headings (the arrows go over them; one row for "Go to tab" 1 to 8), typed: the best match first, no groups | `regress::palette_reopens_full_height_at_the_top` |
| Palette: fuzzy by default; text, glob, regex; mode kept | `ui_panels::palette::tests::the_palette_matches_fuzzy_text_glob_or_regex`, `regress::the_palette_is_fuzzy_and_its_mode_is_kept` |
| Version in Help and About; the version line; CHANGELOG has it | `regress::the_version_is_shown`, `version::tests::the_version_line` |
| Display test: its pages fit, open from Help, show their lines; the logo in pixels | `display_test::tests::the_pages_fit_their_terminal`, `regress::the_display_test_window_shows_its_pages` |
| A file changed only in another window: its last tab closing asks ("Close this window?", a terminal kept), weft's "Save and close" saves it there | `regress::another_windows_unsaved_file_is_asked_about_and_saved` |
| A memo typed in a window just before it closes is written | `regress::a_memo_in_a_closing_window_is_written` |
| A tab dragged well off the tab bar follows the pointer and says what letting go does (New window / Stays), comes back on near the bar, and let go of off it (over the terminal too) opens a new window | `regress::a_tab_dragged_off_the_bar_makes_a_window` |
| A restart chosen in another window asks about every window's unsaved files, in that window | `regress::a_restart_from_another_window_asks_about_every_window` |
| Closing weft with unsaved files asks, then closes | `regress::closing_weft_with_unsaved_files_asks` |
| A restart brings back what was open | `regress::a_restart_brings_back_what_was_open` |
| The timed save writes state.json only when something changed | `regress::the_timed_save_writes_only_changes` |
| Keyboard shortcuts: rows hold still on remove | `regress::keys_window_rows_hold_still` |
| Keyboard shortcuts: + takes the next key (Esc: none, and the window stays), the key then runs the command, ↺ and Reset all go back; the changed filter, search by key, the clash count | `regress::a_key_is_bound_by_pressing_it` |
| The tab bar: click switches, drag moves (the dragged tab stays active), + opens one on the same host, × and middle click close, the menu closes the others | `regress::the_tab_bar_switches_moves_and_closes` |
| The window's buttons at the start of the status bar (☰, side panel, editor, palette, ?, Aa, theme; the ☰ menu and the theme menu open above them, on the screen) and the tab bar's split right and down; the ☰ menu lists every command with its keys | `regress::the_window_buttons` |
| In a narrow window (200 to 1000 px, one tab and six) nothing in the tab bar covers anything else or runs off the window, as seen (cut to its clip): the tab's + was under the palette button; overflowing, the count ran over the buttons on the right; narrower than a window goes, the tabs are cut short before the ☰ | `regress::the_tab_bar_fits_a_narrow_window` |
| More tabs than fit: the tabs out of sight on each side (‹ N, N ›) and in all (N tabs); an arrow brings the next one into view without switching to it, to the first and back; the strip rests on a tab's edge (whole tabs at both ends) after the arrows; a wheel notch moves it one tab each way (it went back where it was), over the tabs and over the scroll bar under them (it shook there), small turns add up to one; nothing of it when all fit | `regress::hidden_tabs_are_counted_each_side` |
| Typing in Files finds hidden names only while hidden files are shown (turned off, the names found with them on were still found), git-ignored names only while those are (they were always found) | `regress::files_search_follows_hidden_files` |
| A path typed or pasted in the Files filter (`/…`, `~/…`, `./…`, `../…`, `C:\\…`) is matched with each file's full path, narrowing as it is typed, in fuzzy and text modes (only the part under the folder was matched: a full path found nothing); one outside the folder shown is gone to (a folder shown, the terminal's folder no longer followed) or opened (a file), one not there says nothing; a file opened so with another open is the one the editor shows (it got a tab, the editor stayed where it was); a text field's right click has Cut / Copy / Paste / Select all, Paste asking the window for the clipboard; a path in the folder (`works/a/doc.html`) is asked of its host too, so one past the first 20000 names is found (it was "0 matches"); the folder of a path typed read as in a shell (`sub/in`: what in sub starts with "in", with the folder's names not indexed), a folder clicked gone on into in the filter, a file clicked opened; a pattern (`sub/*.txt`) is not; a folder named with ( ) + listed in text, fuzzy and glob, escaped (`\(`) in regex, and a folder clicked there put in escaped; a full path pasted in regex mode lists the names under it; outside the folder shown, the mode's pattern after the folders typed matched in the folder they name (`../run/qid-(141|ab)-` and `\.\./run/…` in regex: the two, from a name's start; a glob the whole name, fuzzy the letters in order, text what starts so; it found none), a regex from a name's start only and text what starts so only (`id-(1)`, `id-1`: not `qid-1…`), a regex still being typed said why (`unclosed group`), a folder found so gone on into with its ( ) escaped and its dot left (`a.b\(1\)/`), a pattern past one folder outside said to be only for the last name; on Windows `…\.dot\` (regex) and `…\*-c.txt` (glob) as folders and a pattern, and a path pasted with ( ) still has its row to go there | `regress::a_path_typed_in_files_is_gone_to` |
| A path typed in Files has its `.` and `..` taken out, its root kept (`..` past it stays there, a share's server too); what is taken as a path (`/…`, `~/…`, `./…`, `../…`, `C:\…`, `\server\…`) and what as a name (`.git`, `..x`, `~x`, `C:x`); read with the mode's rules first, then as a path: its start, the folder to list, the name typed after it (`\.\./notes/run/qid-(141|ab)-` and `../…` in regex alike; `~/.config/` a folder in regex too); a full path's folders with no pattern apart from what follows (`/r/p .x.\+/…` from `/r/`), a Windows path's `\.ssh` a folder, a folder's name written for the mode (`a.b\(1\)`) | `ui_panels::side::files::tests::a_typed_path_is_tidied` |
| The file filter's names without what git ignores: a root that is no repository, the repositories under it each by its own .gitignore (a nested one too), an ignored folder not gone into; local and agent.py alike | `host::tests::tree_can_leave_out_what_git_ignores` |
| Every list's search field (Help, Keyboard shortcuts, Memos, the editor's Tabs menu, Fonts, the terminal tabs' list): the keyboard on opening, Up/Down choose, Enter takes (Help runs, shortcuts waits for a key), a line when nothing matches (the palette too); words in any order (ctrl shift f); memos found in their text, that line shown; the Tabs menu's search its own | `regress::list_fields_take_the_keys` |
| "N tabs ▾" lists every tab: a row switches to its tab and brings it into view, the list closes; the box narrows it ("no tab matches"), Enter takes the first shown; × closes a tab and the list stays open; after a search showed none and was cleared, every row is in the list again (they were cut off, the popup left short); all fitting, the count is there still (after + and connect) and opens and closes it, a row switches; Ctrl+Shift+A opens it, overflowing with it open keeps it, Esc closes it, focus mode ignores the keys; Up/Down and Enter, opened again from the first row | `regress::the_tab_count_lists_every_tab` |
| Graphics backend…: auto / wgpu / OpenGL, what draws now shown, saved in settings.json ("renderer") as the next start reads it, kept after a restart, auto saved as no value | `regress::the_graphics_backend_is_chosen_and_kept` |
| The graphics backend by system and setting: wgpu on Windows and macOS, OpenGL elsewhere, the names accepted, DirectX 12 on Windows, where the newest frame is shown and none queue | `renderer_tests::the_graphics_backend_by_system_and_setting` |
| Windows: a window draws once for each time the desktop is put together, each window by itself, at once after a pause | `pace::tests::a_window_draws_once_a_turn` (key to screen on a real GPU measured by hand: 39 ms before, 20 now, and the same with 38 frames more allowed to queue, 190 and more before) |
| Windows: winit's own hidden window is told from weft's and never held back | `pace::tests::winits_own_window_is_known` |
| Windows: closed windows are not kept in the pace | `pace::tests::windows_closed_are_let_go_of` |
| Windows: the wait for the desktop ends whether or not Windows answers | `pace::tests::the_wait_for_the_desktop_ends` |
| Commands one by one: focus mode, cursor shape, font and UI size with their limits, hidden files, markdown breaks, theme: system, local shell, zoom, focus left/right/up/down, history, memos, privacy, features, open memo, theme, fonts, settings.json | `regress::commands_do_what_they_say` |
| Each search opens as last set, also after a restart: the Search panel (mode, ignore case, hidden), the editor's find (mode, match case), find in a terminal (Aa) | `regress::searches_open_as_they_were_last_set` |
| When a terminal's program ends, its notice covers none of the text: the text is raised above it (it covered the last line); text that does not reach it stays put | `regress::the_exit_notice_covers_no_text` (no line cut at the top; three lines stay where they were while the program ran) |
| Ending a terminal ends its process group and nothing else, by the system call: another group is untouched, groups 0 and 1 never signalled (procps-ng 4.0.4's `kill -TERM -<pid>` signalled the group named by the pid's first digit, and every process of the user for 1…) | `pty::tests::ending_a_terminal_ends_its_group_only` |
| Ending a terminal or a connection on Windows ends all it started by its job object (no taskkill), an orphan whose parent has gone too, and nothing else | `pty::tests::ending_a_tree_ends_its_orphans_too` |
| A serial port that does not open says why in weft's words on each system: not there (Windows' NoDevice, Linux's and macOS' missing file); refused: another program on Windows, the port's own group by name on Linux and macOS, not "in use" | `pty::tests::a_serial_port_that_does_not_open_says_why` |
| The UI's text is a proportional font on every system (fonts found by file name in any folder under the font folders, or as fontconfig picks; without a UI font of the system's, egui's own, not the fixed-width icon font) | `theme::tests::the_ui_font_is_proportional_everywhere` |
| Copy mode's cursor on the blank bottom rows while the pane is made shorter (size not taken yet): its row stays in sight and the scroll in range (it overflowed: a panic in debug) | `regress::copy_mode_at_the_bottom_while_the_pane_shrinks` |
| A host that runs its own command (ForceCommand, a bastion's menu), used and left with code 0, with one line at once too, or one that only says something and ends, or one whose menu prints a quoted "exec", or a menu left with one line and code 1, or one that asks with a colon: not started again as Windows', the host not changed (a refusal ends at once, a password at most; one ended with 0 says 'exec') | `regress::a_host_with_its_own_command_is_left_as_it_ends` |
| A Windows host's refusal after the host key's yes, a mistyped password, the password and a one-time code (four lines typed): told by cmd's quoted exec (in the language's quotes), PowerShell next | `regress::a_windows_hosts_refusal_after_a_password_and_a_code_still_moves_on` |
| A refusal of `exec` told in any language's quotes (English and Korean '…', German "…", Czech „…“, French « … » with its spaces), not weft's own command | `host::tests::a_refusal_of_exec_is_told_in_any_language` |
| A chosen shell named bash that does not start: the login shell instead (weft's command starts bash before it says which shell it starts) | `regress::a_chosen_bash_that_does_not_start_falls_back` |
| weft's own run (Rerun, the palette) on a host whose shell has no start marks (dash): a block; while a command runs there, not at the prompt (refused), and the close check knows it runs | `regress::a_run_on_a_dash_host_is_a_block` |
| weft's own run on a host whose shell weft has nothing for (its guesses out of sight): sent, not "pane is busy" | `regress::a_run_on_a_plain_host_is_sent` |
| Records' folder for a quick command is where it ran (a shell that marks its starts and one that does not, two commands each) | `regress::a_records_folder_is_where_the_command_ran` |
| A terminal started again: its first commands are in Records too | `regress::a_restarted_terminals_first_commands_are_recorded` |
| A terminal whose boot says it started nu gets nu's cd (no `cd --`), bash a POSIX sh's; Files of one host send nothing to another host's terminal | `regress::a_terminal_that_started_nu_gets_nus_cd` |
| A question answered with the answer on the screen is a menu's; a password's, a code's or a PIN's is asked with echo off, in any language | `term::guess_tests::a_menus_answer_is_seen_a_passwords_is_not` |
| ssh's own failures in its words (a bad option in its config too), and docker's and kubectl's, are not taken for a shell's refusal | `regress::ssh_says_it_failed_in_its_own_words` |
| weft's own run in a local terminal on Linux and macOS keeps its first letter, and what was on the line goes (weft's key where the integration bound it, Ctrl-U otherwise, not Esc); Files' cd here is a cd there (not PowerShell's), into a folder with a space, $, brackets and a quote | `regress::a_run_in_a_local_unix_terminal_keeps_its_first_letter` |
| weft's own run in Windows' PowerShell (5.1, 7) and cmd: what was on the line goes (weft's key in PowerShell, Esc on a write of its own in cmd), the command whole; in nu, Ctrl-U (by the shell that started); the block has the command's text (cmd's had none); Files' cd here into a folder with a space, $, brackets and a quote, in each shell's words | `regress::a_run_in_a_local_windows_terminal_keeps_its_first_letter` |
| A chosen shell that does not start after a slow password, a mistyped one (ssh's "Permission denied, please try again") and a one-time code, each answered after a pause (the question guessed a prompt, not the shell's): the login shell instead; one typed into and ended with an error is kept, and one whose connection is lost (255) | `regress::a_chosen_shell_after_a_password_and_a_code_still_falls_back` |
| "Shells…" saves only what was changed in it (a local shell set elsewhere stays, is shown after a Save and kept by a second; a change back saved again in the same window is saved); a new local choice is tried again for every local profile | `regress::the_shells_window_saves_only_what_was_changed_in_it` |
| A terminal started again whose host has been given a shell that does not start: the login shell instead, as for a new terminal (the first start's prompt was kept as seen) | `regress::a_restarted_terminal_falls_back_from_a_chosen_shell_too` |
| The first line shows in every layout: each pane's first row holds it, whole; a shell at its prompt and one that has ended; scale 1, 1.5, 2; side panel off and on, the font larger and smaller, split right and down, focus mode in and out; just after each change and once it is taken | `regress::the_first_line_shows_in_every_layout` |
| A Windows host that ends the session with code 0 after refusing weft's POSIX command (Windows' OpenSSH with a terminal always does; issue #3), in English or German ("exec"), weft's run in its PowerShell then empties the line first (Esc, its command after it), a second run meanwhile is refused, a key typed meanwhile goes after the command, at its time, and Ctrl-C meanwhile drops it: the next shell, PowerShell, is tried, and kept | `regress::a_windows_hosts_refusal_ended_with_0_still_moves_on` |
| A terminal's first lines stay in sight (issue #4): an ended remote session's lines, at the display's scale 1 and 2, heights a pixel apart, just after a change (size not taken yet), after it is taken, and a height moving every frame | `regress::a_terminals_first_line_is_in_sight` |
| A Windows host (`cmd /c` as Windows' OpenSSH runs a command): weft's POSIX command fails, PowerShell is tried and kept ("shell": windows): weft's integration (a command runs, the folder followed), the agent on Python by the list (Files lists a folder), no Python said as on any host (where python, the list's button), PowerShell at once after a restart; a shell neither runs: a plain ssh, unsupported said; kept as Windows but POSIX now: POSIX tried and kept; two terminals failing together: one failure; ssh's own failure left as it is; the next run: one kept as unsupported tried again (logged) | `regress::a_windows_host_gets_powershell_and_the_agent` |
| A Windows host's commands: PowerShell saying it started, in the folder, with weft's integration; the agent's Python search with the same message (where python); 0.10.5's "plain" read as Windows; its cd and serial; Windows paths | `host::tests::windows_hosts_get_powershell` |
| The agent's Windows parts on Windows' Python: search with no grep (hidden and binary files left out), processes (its own among them), memory and disk, /C:/ paths | `host::tests::the_agent_runs_on_windows` |
| Every command weft puts on a command line (terminal, agent, serial bridge; POSIX and Windows) stays under 8000 bytes | `host::tests::the_commands_fit_a_command_line` |
| Every shell weft has an integration for, of those installed (Git's bash and dash here; CI's Linuxes have zsh, fish, ksh, mksh, ash, tcsh), started as the chosen shell and, the full ones, as the login shell too (the shell asked for must be the one running; another sh and its shells: `WEFT_TEST_SH`): full ones whole; partial ones tell each prompt, the exit code and the folder, not the command's text; tcsh starts as it is; a chosen shell not there is said (the login shell named without `.exe`) and the login shell runs, a sh with the sh family's part and no error at its prompt (bash as sh); the support table by name and path | `host::loopback::each_shell_here_gets_what_weft_has_for_it` |
| OSC 133 marks told twice (fish 4's own and weft's script's): one command is one block with its exit code, a failing one that prints nothing too | `term::guess_tests::marks_told_twice_are_one_block` |
| Guessed blocks kept out of sight: no block, yet the prompt and a command's probable end are told; what is kept stays small; the shell's own marks show; a question guessed a prompt (ssh's password, a code, yes/no) is not one to send to nor the shell's, the shell's prompt after it is (oh-my-zsh's `~` too), a program's "45%" then is not | `term::guess_tests::guesses_can_be_kept_out_of_sight` |
| A font is found by its file name in any folder, any depth, the first folder's first | `theme::tests::a_font_is_found_by_its_name_in_any_folder` |
| Several rows picked in Files: Shift+click a range, Ctrl+click one more or less, a box dragged from the space below the rows, Ctrl+A, Esc; their menu copies their paths and deletes them all after one question; dragging one drags them all | `regress::several_files_are_picked_together` |
| Rows dragged out of the window go to the system's drag (to a browser's upload, a file manager): files on this PC as they are | `regress::files_dragged_out_of_the_window` |
| X11: the drag out speaks XDND to an app taking drops (Xvfb): entered, positions answered, dropped, the files given as text/uri-list, finished | `xdnd::tests::files_dropped_on_an_x11_app` |
| Files as text/uri-list: file URIs, percent-encoded, CRLF | `xdnd::tests::files_as_a_uri_list` |
| A folder picked with what is in it is taken once (deleted, copied, dragged) | `dragout::tests::a_folder_once_with_what_is_in_it` |
| Files of the same name copied to one folder at once each get a name of their own | `transfer::tests::same_names_copied_together_both_arrive` |
| The editor's buttons stay put while the word beside Save changes (memo: editing…, ✓ saved, saved automatically; a file: unsaved, saving…, ✓ saved) and while Copy says ✓ copied | `regress::the_editor_buttons_stay_put` |
| A row's written width counts a wide character as two columns and a coloured blank (the running badge measured characters and drew over a full row of Korean) | `term::tests::a_rows_written_columns` |
| Copy mode and scrolled back are said in the status bar, not drawn over the terminal's text | `regress::copy_mode_and_scrollback_are_said_in_the_status_bar` |
| A half syllable the IME let go of (its end in a frame without the focus, the IME off and on) is not left at the cursor taking Enter and Backspace | `ui_term::tests::a_syllable_left_by_the_ime_is_let_go` |
| A running command whose badge has no room (its row full, or scrolled away) has its time in the status bar | `regress::a_running_commands_time_shows_when_its_badge_cannot` |
| The Settings window: a checkbox applied and saved at once; a host kept forgotten on a second press; Advanced applies settings.json's text, says where it is not valid, names a setting weft does not know | `regress::the_settings_window_changes_settings` |
| settings.json changed outside is read within a second and applied, not written over; not valid (being edited), nothing written to it, said once; valid again, taken | `regress::settings_json_changed_outside_is_taken` |
| A setting changed outside and another in weft before weft read the file: both kept, then quiet; a BOM read | `regress::settings_json_and_weft_both_changed_keep_both` |
| The Settings window's changes take effect beyond the value (Files following); a host a tab uses is not forgotten | `regress::the_settings_window_takes_effect` |
| settings.json changed outside to an f32 number (window scale 1.3) is taken; Advanced's Apply puts over only what its text changed (a host kept meanwhile stays) | `regress::settings_merges_go_by_what_changed` |
| A setting set back to empty leaves settings.json too; settings.json read empty for a moment (an editor saving) is not taken for the defaults; made when opened in the editor and there is none | `regress::settings_json_edge_cases` |
| weft started on a settings.json with a value not of its kind: fixed under Advanced, all of the fixed file is used and saved (hosts, theme kept); not taken for valid by a look at it | `regress::a_settings_json_fixed_under_advanced_keeps_all_of_it` |
| A host kept while settings.json was not valid (its tab open) is not lost when the file is fixed without it | `regress::a_host_kept_while_settings_json_was_broken_stays` |
| Hosts added at once outside and in weft are both kept (merged one by one); an old settings.json with a value not of its kind still brings its tabs back | `regress::hosts_merge_one_by_one` |
| The same setting changed in weft and in settings.json before weft read it: the later one wins, either way | `regress::the_later_change_of_a_setting_wins` |
| settings.json held open by a program that lets others write but not move it over: saved in place, the old file kept as settings.json.prev (Windows) | `regress::settings_json_held_open_is_saved_in_place` |
| weft run more than once: a window each in state.json; one closed while another runs is kept as closed, the last stays; those closed are told of once, as the first weft starts (those the setting leaves closed: not, but with shells on hosts); ended at once, all come back (or the last, or none, by the setting); a restart keeps its window for the new weft; a state.json of one window (0.12.2) is that window | `regress::each_weft_is_a_window` |
| Closed windows kept: the last ten and those with shells on hosts, each taken once, without the shells another window shows by then | `instances::tests::closed_windows_are_kept` |
| A window whose lock looks held for a moment (a program being started holds a copy of it) is still taken: opened again, or with restore "none" let go of, not left behind | `instances::tests::a_window_held_for_a_moment_is_still_taken` |
| A process of this id running now: this one is, one that ended is not (a restart's window left to its new weft only while that runs) | `pty::alive_tests::a_process_running_or_not` |
| The tabs live in state.json: an old settings.json's move there (settings.json.bak kept); settings.json not valid at the start, the tabs still come back and the file is not written over | `regress::the_tabs_live_in_state_json` |
| A tooltip waits for the pointer to rest (0.8 s), on each thing anew: passing over Files' rows shows none | `regress::a_tooltip_waits_for_the_pointer_to_rest` |
| A character weft's fonts lack (kana, Thai, …) is found in a font the system has installed and drawn with it; one no font has stays a box, asked for once | `fallback::tests::a_character_the_fonts_lack_is_found_in_the_systems`, `regress::a_character_weft_lacks_is_drawn_with_an_installed_font` |
| Deleting to the trash: freedesktop.org's (files/, a .trashinfo with the path percent-encoded and the date, name.2 for a second), macOS' ~/.Trash, the agent's the same | `host::tests::deleting_to_the_trash_keeps_where_it_was` |
| ssh's host key question from weft's askpass is asked in weft's window on every system, its answer ssh's; a ticket weft did not give gets no | `regress::a_host_key_question_is_asked_in_weft_s_window` |
| The help in Korean and English, the same topics; switched in its window and kept | `help::tests::the_help_is_in_korean_and_english`, `regress::the_help_switches_between_korean_and_english` |
| A folder opened as a file over a Windows host's agent is shown in Files | `regress::a_windows_host_gets_powershell_and_the_agent` |
| A custom profile's way in that fails (any tool's words) is left as it is | `regress::a_custom_way_in_that_fails_is_left_as_it_is` |
| A password given serves terminals waiting at a question in any language | `regress::a_password_given_once_serves_the_waiting_terminals` |
| bash's wls and wtable need no Python in the shell: the agent lists, weft splits | `regress::wls_and_wtable_need_no_python_in_the_shell`, `app::tests::a_tables_text_is_split_into_its_columns`, `app::tests::wls_entries_come_from_the_agents_list` |
| fish in vi mode: its mode prompt is the prompt's, not the command's output | `host::loopback::each_shell_here_gets_what_weft_has_for_it` |
| weft's run empties the line in bash's vi command mode | `regress::a_run_empties_the_line_in_any_editing_mode` |
| weft's run empties the line in PowerShell's Emacs mode, set after the integration | `regress::a_run_empties_the_line_in_powershells_emacs_mode` |
| The downloads folder is the system's (XDG user dir, Windows' known folder) | `host::tests::the_downloads_folder_is_the_systems` |
| One file by two names is asked of the file system | `host::tests::the_same_file_is_asked_of_the_file_system` |
| An event as plain JSON keeps any UTF-8 text | `term::tests::osc7777_plain_json_keeps_any_text` |
| A run weft sends is its block's command, not what was left on the line (cmd: B marks, no C; a guessed block too) | `term::guess_tests::a_run_weft_sends_is_its_blocks_command` |
| A shell that marks its commands' starts stays so after an empty Enter (zsh, bash < 4.4 send no start for one): a continued line is not a running command, Ctrl-C at it makes no block | `term::guess_tests::a_shell_with_start_marks_stays_so_after_an_empty_enter` |
| A shell with prompt and exit marks but no start mark (the sh family): its command starts at the first Enter at its prompt (running from then: not at the prompt), Enters typed into what runs leave its output where it began, an Enter on an empty line starts nothing (after a key a program took, or a line emptied with Ctrl-C, either) | `term::guess_tests::a_shell_without_start_marks_takes_the_first_enter` |
| bash with a user's `set -u` and a PROMPT_COMMAND array whose later element sets PS1, or a string ending in `;`: weft's marks on every prompt, nothing unbound | `host::loopback::bash_keeps_its_marks_with_a_users_prompt_command_array_and_set_u` |
| A PS1 exported by the user's profile: the shells started from the sh family's are quiet | `host::loopback::an_exported_ps1_leaves_the_shells_started_from_it_quiet` |
| No $SHELL and no bash (busybox alone on PATH): sh, integrated (it did not open) | `host::loopback::no_shell_variable_and_no_bash_gets_sh_with_its_integration` |
| FreeBSD's and NetBSD's sh (no command in a prompt): the prompt left as it was, the rest of the integration still run | `host::loopback::a_bsd_sh_keeps_its_prompt` |
| A shell with part of the integration (dash, chosen for a host) says what is not there, once a run; exit codes, no made-up command text, no history; "Shells…": the choices and the table, kept in settings; a chosen shell not there, and one that does not start: said, the login shell instead; a shell weft has nothing for: said, nothing guessed shown | `regress::shells_say_what_weft_has_for_them_and_can_be_chosen` |
| A host that cannot unpack weft's command (nothing on the PATH; a bundle that does not unpack): the terminal says so and is the user's shell; the agent says so and ends as failed (127) | `host::loopback::a_host_that_cannot_unpack_gets_a_plain_shell` |
| macOS' /usr/bin/python3 without the Command Line Tools (a made-up uname, xcode-select and python3): not run, xcode-select --install said; with the tools it is found | `host::loopback::a_macs_python_that_only_asks_to_install_is_not_run` |
| A local terminal on macOS and Linux: the remote bootstrap run by the local sh (Git's sh here): weft's integration (prompt, exit code, output, folder) | `host::tests::a_posix_local_terminal_is_integrated` |
| weft's bash reads a login shell's files as bash does: /etc/profile first (one that loads ~/.bashrc: it is loaded with no file of the user's), then only the first of ~/.bash_profile, ~/.bash_login, ~/.profile; ~/.bash_logout as it ends | `host::tests::bash_reads_a_login_shells_files` |
| Focus mode's label has its own strip: it covers no button and no pane (it covered a split pane's close button); a click on it leaves | `regress::focus_mode_label_covers_nothing` |
| Zoom's and focus mode's labels, alone and together, cover neither each other nor a button (in focus mode they were drawn over each other); each still works | `regress::zoom_and_focus_labels_cover_nothing` |
| The status bar: text size and UI scale buttons, the terminal's size, an agent that is not there with reconnect and password… | `regress::the_status_bar` |
| Dialogs fit a small window | `regress::dialogs_fit_a_small_window` |
| Esc closes every dialog, menu and picker; it goes to what has the keyboard (the shell, a composer or the palette on top) | `regress::every_dialog_closes_on_escape`, `regress::escape_goes_to_what_has_the_keyboard` |
| The composer sends on Enter (its text then its Enter, not asked about as a paste, bracketed or not); Tab completes | `regress::the_composer_sends_on_enter`, `app::tests::completion_lcp_then_cycle` |
| A memo is typed and saved by its button; its tab is named after its first line; the list, newest first | `regress::a_memo_is_typed_and_saved`, `ui_panels::editor_ui::tests::memo_tab_is_named_after_the_first_line`, `app::tests::memo_list_newest_first_with_titles` |
| Privacy: "never" reads 0 while typed in | `ui_panels::dialogs::records_window::tests::never_reads_zero_once_clicked` |
| Restart: a newer weft lights the button | `regress::a_newer_weft_offers_a_restart` |

## Panels and layout

| What | Test |
|---|---|
| Panels move anywhere; junctions; hidden keep place | `app::layout::layout_tests::*`, `app::tests::layout_split_and_remove` |
| The Git tab's Branches: branches, a remote's, tags and stashes listed; check out, rename in place, stash with a message and pop, a tag deleted at a second press, a branch shown in the Log | `regress::the_branches_section_checks_out_renames_stashes_and_deletes` |
| Refs and stashes read (a remote's HEAD left out, the one checked out); each act's git arguments, never an option | `gitrefs::tests::refs_and_stashes_are_read`, `gitrefs::tests::each_act_asks_git` |
| The editor's Tabs list shows every open tab by kind (files, git) and every memo, one search, a click goes to the tab | `regress::the_tabs_list_shows_each_kind_and_goes_to_a_tab` |
| A popup (tool panel: Help, Settings…) minimizes by its – into the status bar (a button there or its command brings it back, Esc passes it by; closed while minimized, it opens again shown); "N popups ▴" lists them to bring to the front, minimize, close (one or all); two minimized are "2 minimized ▴" with the panels; the window's `tools_min` and the dialog agree; the commands minimize all / bring back; in focus mode they wait in a corner; a question has no – | `regress::popups_minimize_into_the_status_bar` |
| Each tool panel has its own title (its id), found again by it | `tools::tests::every_tool_has_its_own_title` |
| Help, Settings, Keyboard shortcuts, the serial log open in the editor as a tab (title-bar button): popup gone, drawn in the tab, Esc leaves it, its command shows the tab; "open as a popup again" pops it out still open; the tab's × closes it, the tool closing itself closes its tab; the status bar's ? shows the tab; its editor minimized, F1 brings it back; Settings' tab closed with settings.json edits not applied stays a popup; the keyboard in a popup, Ctrl+F4 closes no tab under it; Fonts has no such button | `regress::tools_open_in_the_editor` |
| The Tabs list closes every tab of a kind: a × by each heading (files, Git, open memos) and "Close file tabs" etc. in a tab's menu (dimmed for the only one of its kind); unsaved changes asked first; a search does not narrow it | `regress::the_tabs_list_closes_a_kind` |
| A border dragged changes only the two panels beside it (terminal | side dragged, the editor left of the terminal changed too) | `app::layout::layout_tests::a_border_moves_its_two_panels_only` |
| Split side panels / editors; old settings load | `app::layout::layout_tests::a_second_editor_beside_the_first`, `settings_from_before_split_panels_still_load`, `ui_term::tests::dragging_a_pane_header_moves_the_pane` (second editor by its grip) |
| Side panels following the terminal | `ui_panels::layout::tests::side_panels_that_follow_the_terminal_follow_it` |
| Files follows the terminal that has the keyboard: a click on a tab, Alt+number, Ctrl+Shift+Tab, the tab left after one is closed, a click in a pane of a split; switched on it goes there at once, switched off it stays (a tab click left it in the folder of the tab before) | `regress::files_follow_the_terminal_that_has_the_keyboard` |
| Side panels and editors split, without overlapping | `regress::panels_split` |

## Files, search, transfer

| What | Test |
|---|---|
| Listing; protected Windows links hidden; paths | `host::tests::local_backend_roundtrip`, `listing_leaves_out_protected_windows_links`, `app::tests::paths` |
| Hidden / git-ignored switch | `host::tests::list_can_leave_out_what_git_ignores` |
| A folder of thousands of ignored files is listed (it hung) | `host::tests::a_folder_of_thousands_of_ignored_files_is_listed` |
| A list's filter takes words, each anywhere, marks joined; the terminal's find a phrase | `find::tests::a_list_filter_takes_words` |
| A path read with its mode's rules, folder by folder: escapes taken out (`\.\.` in regex is `..`, `\[1\]` in glob `[1]`), a regex's `.` the dot it also matches, a pattern's part kept as typed; `\` separates in text and fuzzy and in a Windows path but before a pattern's character a name may begin with (`\(`, `\[`, `\{`: `C:\me\.ssh\`, `C:\src\*.rs` are folders); a name written so the mode reads it as itself | `find::tests::a_path_is_read_with_its_modes_rules` |
| Fuzzy / glob / regex | `find::tests::*`, `editfind::tests::*` |
| Glob: text with no wildcard is found anywhere in the name (or a command); a pattern is the whole name, and in a line anywhere in it (`TODO*fix`, the part marked; `/**/` no folder or any) | `find::tests::glob_without_a_wildcard_is_contained` |
| Grep modes (local and agent) | `host::tests::local_grep_modes_and_hidden`, `local_grep_text_or_regex` |
| Search leaves out what git ignores when asked (each repository by its own .gitignore, a nested one's too, an ignored folder not read), all of it when asked; local (ripgrep's walk) and agent.py with rg, grep and neither alike | `host::tests::grep_can_leave_out_what_git_ignores` |
| Search in files every way: each mode (text, fuzzy, glob, regex), case, hidden and git-ignored files in or out, finds exactly the lines weft's matcher says (grep's special characters, Korean, é, CRLF line ends: `$` before a \r, `^$` a blank one), never node_modules or a binary file; regex's \w \s \d \b on Korean too; local and agent.py with rg, grep (on Windows its pattern on stdin: msys took the backslashes out of the command line) and neither (POSIX [:classes:]), BusyBox's grep where there is a busybox, without a locale (as under ssh) alike; every line matched again by weft as the panel does; how it searched said (rg: no note; else via grep or python with a note) | `host::tests::search_finds_the_same_every_way` |
| The names typed in Files are looked for in: hidden and git-ignored in or out, all four ways, local and agent.py alike | `host::tests::tree_follows_hidden_and_ignored_every_way` |
| Tree like the agent | `host::tests::tree_lists_names_like_the_agent` |
| A folder the name list may not read (another user's): said with why, by the local list and agent.py alike, the rest listed | `host::tests::tree_says_the_folders_it_could_not_read` |
| Files: an open folder that could not be listed says why under it (not shown as empty), an empty one says so; the search says the folders it could not read | `app::tests::files_say_why_a_folder_shows_nothing` |
| Show in the tree of a file far down a long folder: its folders opened, it selected and scrolled into view (it was selected out of sight); Search's Show in Files too | `regress::show_in_the_tree_scrolls_to_it`, `regress::the_search_tab_finds_text_in_files` |
| The filter's name list, nearest first: at the limit a folder next to the root is kept however big a deep one is; a link to a folder is gone into, a link back up not gone round; local and agent alike | `host::tests::tree_lists_the_nearest_first_and_through_links` |
| Transfer ops; any host to any host; no overwrite | `host::tests::transfer_ops_copy_a_folder_in_chunks`, `transfer::tests::*` |
| The list of copies grows as more start (it kept the height it came with) | `transfer::tests::the_list_of_copies_grows` |
| History search | `ui_panels::side::history::tests::history_search` |
| The Files filter: fuzzy and regex (said when it can't be read), a click selects, a double click or Enter opens, the menu copies the path and shows the file in the tree | `regress::the_files_filter_finds_names` |
| The Search tab (from the » menu of a narrow panel): matches by file, ignore case, a click opens at the line, the menus copy path:line and the line, and show the file in Files | `regress::the_search_tab_finds_text_in_files` |
| The Search tab's controls are inside a narrow side panel (the Search button was cut off at its edge) | `regress::the_search_tab_finds_text_in_files` |
| A right click in a terminal set to copy / paste (the default on Windows): copies the selection and lets it go, pastes the clipboard when nothing is selected; Shift+right-click opens the menu, whose Paste pastes (into the terminal, not the menu's button); set to menu: the menu | `regress::a_right_click_copies_or_pastes` |
| A search stops: by Stop or the next search, with what it found; this PC's on a thread of its own (a whole home folder's held up Files and opening files for a minute); a stop of another search leaves the one going on alone; the agent's by rg, grep or Python, one asked before but started after stopped at once | `host::tests::a_search_is_stopped` |
| A terminal tab renamed on the tab (double click, its menu, the palette): Enter keeps it, Esc leaves it, empty gives its host and folder back, Enter on those as they were names it nothing; found by it in the tab list; kept with the session beside its panes, a state.json without names read as ever | `regress::a_tab_is_renamed` |
| Windows: a terminal tab moves to a new window and back (Move to new window / Move to window), its session the same; a window left with no tab closes; a tab dragged out of the window opens a new window where it is let go of, onto another window's tab bar it goes there between the tabs it was dropped between, the only tab of the main window stays; a file opened in another window opens in its editor; opened again from the main window it is shown there, not copied; what a terminal there says (a notice) shows there; another window's × closes it and its sessions (but shells held on hosts), not weft; weft's own dialogs (Settings) show in one window, not in each | `regress::a_tab_moves_between_windows` |
| Windows come back with weft: closed and started again, the other windows open again, each with its tabs and its files (kept in the main window's place in state.json); one closed before does not come back | `regress::windows_come_back_with_weft` |
| The Search tab searches as typed (no Enter, one search a moment after the last key), again when ignore case or the mode changes; a bad regex said under the field, not toasted; a glob found anywhere in a line, that part marked; emptied, the results go; the folder alone changed (the terminal followed) not searched again, said, a result opened on its own host | `regress::the_search_tab_searches_as_typed` |
| Two side panels on one tab, each its own folder: a key typed goes in once (History too), the one typed in searches its own folder as typed | `regress::two_side_panels_on_one_tab` |
| A side panel or an editor closes from its header: one of two by its x, the other stays; the last hidden by its bar or the grip's menu (the editor's files kept), its key brings it back where it was | `regress::a_panel_closes_from_its_header` |
| Two searches at once: the second's shown, the first's answer passed over; one going on shows its seconds and Stop, which asks its host, and what it found so far, said so | `regress::a_search_is_replaced_or_stopped` |
| A search's lines handed on as found, before its answer: this PC's (the first at once, not with the answer), through a Conn (its id, before the answer, not taken for it), the agent's with rg, grep and Python (none without an id; one held back sent by its timer); all of them, none past the limit; .venv, venv, build, dist, .cache, .tox left out unless what git ignores is searched; Python reads a fuzzy word on a long line in one pass; GNU grep gets \w \s \d \b as classes taking no fewer characters; what grep reads otherwise (\b{end}, a backslash or a class in brackets, && -- ~~) not given to it | `host::tests::a_search_shows_what_it_found_so_far` |
| A search's lines found so far shown in the window that asked, matched again, by file and line; an older search's not; the answer takes their place; one that fails keeps them, said so | `app::tests::a_search_shows_its_lines_as_found` |
| History is a list to pick from: Ctrl+Shift+H gives its field the keyboard, Down/Up choose a row, Enter opens it with its output (the field keeps the keyboard), typing starts at the first again; its mode is its own (changing the file panel's leaves it as it was) | `regress::history_is_picked_from_by_keys` |
| The Commands tab: newest first, how each ended, a click goes to it, copy command and output. History: what was recorded, found by text, in the output when asked, opened with its output; Records… | `regress::the_commands_and_history_tabs` |
| New folder, new file, rename, delete (this PC) | `host::tests::file_operations`, `fileops::tests::parents_and_names` |
| The same as the remote agent does them (agent.py, run by python) | `host::tests::agent_file_operations_match_the_local_ones` |
| A file dragged onto a folder is copied; Send to the other Files panel | `regress::dragging_a_file_onto_a_folder_copies_it`, `regress::send_to_the_other_files_panel` |
| The eye menu shows and hides hidden files | `regress::files_show_hidden_from_the_eye_menu` |
| The same from a row's menu; Esc cancels a delete | `regress::files_new_folder_rename_delete` |
| The hint beside a dragged file leaves its row readable | `transfer::tests::the_drop_hint_leaves_its_row_readable` |
| Procs on this PC: list and kill; in its panel, found by PID, USER and COMMAND as shown (not the row's JSON: quotes, doubled \ in paths), "N of M processes" said, a no-match line, every row (not 400) | `host::tests::local_processes_list_and_kill`, `regress::procs_lists_this_pc` |
| A process list from another host is dropped | `app::tests::a_process_list_from_another_host_is_dropped` |
| The structure holds (architecture.md 0.2/0.3/0.6): weft-core has no egui, the model draws nothing, egui ids carry the window, requests are typed, weft closes by its main window | `structure::weft_core_draws_nothing`, `the_model_does_not_draw`, `egui_ids_carry_the_window`, `requests_are_typed`, `weft_closes_by_its_main_window` (Close to the main window) |
| Agent requests are typed (`agent::Op`); their JSON is what the agent has always read | `agent::tests::ops_are_the_agents_json` |
| A window's ids, tab bar state and search numbers are its own | `app::tests::a_windows_own_state_is_its_own` |
| App-wide notices in the window last focused, a terminal's in its window | `app::tests::notices_go_to_their_window` |
| An answer goes to the window that asked; that window closed: a save kept, a panel's list dropped | `app::tests::an_answer_goes_to_the_window_that_asked` |

## Editor and markdown

| What | Test |
|---|---|
| Markdown rendering kept byte for byte | `md::tests::*` |
| Lists nest as on GitHub (two spaces under "- ", three under "1. "; one is the next item); mixed kinds count every level | `md::tests::lists_nest_as_on_github` |
| Ordered items: 1. i. a. by depth, numbered from the first one's number ("1." for each counts up), roman and letters past 26 | `md::tests::ordered_items_are_numbered_by_depth` |
| Bullets know their depth (drawn ● ○ ■ □); a task's box stands for its bullet | `md::tests::bullets_know_their_depth` |
| An item's text is further in than its parent's whatever the spaces, a paragraph of it under its text, and nothing moves when the cursor comes to the line | `md::tests::list_text_keeps_its_place` |
| A list item wraps under its own text (hanging indent), a link too long for the row is cut where it starts with its marker on the same row (it went to the left edge, the bullet over the row above); every char, row end and cursor place kept; wide: as egui lays it out | `md::tests::list_items_wrap_under_their_text` |
| A last list item with nothing after its marker ("3. " at the end) is a whole row tall below the one before (it was a hair tall, its number over the item above) | `md::tests::an_empty_last_item_is_a_whole_row` |
| Tables: fit the width, wrap in columns, rows' source | `md::tests::tables_hide_pipes_and_align_columns`, `a_wide_table_wraps_inside_its_columns` |
| Unsaved / saved / copied marks; Rich ⇄ Source; Read mode | `regress::editor_marks_buttons_and_read_mode` |
| Double-click selects a word (Hangul, line ends) | `widgets::word_tests::*` |
| Memos never ask to overwrite their own save | `ui_panels::editor_ui::tests::memos_never_conflict_with_their_own_saves` |
| Find / replace | `editfind::tests::*` |
| Syntax colours: many languages, a changed line gives what the whole file gives, find marks; speed (ignored) | `highlight::tests::*` |
| Hidden images leave the GPU | `regress::hidden_images_leave_the_gpu` |
| A file is laid out when it changes, not once a frame; again with new fonts | `regress::the_editor_lays_a_file_out_once` |
| Tables far down a document are drawn when scrolled to | `regress::tables_far_down_a_document_are_drawn_when_reached` |
| Images, PDF pages | `media::tests::*` |
| An SVG is drawn at the size it is shown (sharp when bigger, within what the GPU takes), its text too, and reads no file it points at | `svg::tests::draws_at_any_size`, `svg::tests::a_huge_one_is_drawn_within_bounds`, `svg::tests::draws_its_text`, `svg::tests::reads_no_files` |
| An SVG is drawn by a weft of its own, limited in memory and time: one made to use it all ends that one and says so, not the terminals; one not wanted any more is ended | `svg::tests::a_hostile_one_ends_only_its_drawing`, `svg::tests::an_unwanted_drawing_is_ended`, `svg::tests::too_much_at_a_zoom_keeps_a_picture`, `svg::tests::asked_and_answered`, `svg::tests::the_drawing_weft` (the drawing weft of the tests) |
| An SVG in two editors of different sizes is drawn once, for the bigger | `regress::an_svg_in_two_editors_is_drawn_once` |
| An SVG opens as a picture; one button turns to its source and back, edits show in the picture, zooming draws it again, Ctrl+S from either, a broken one said and mended, hidden it leaves the GPU, a place in it opens the source, shown again as it was after a restart | `regress::an_svg_is_a_picture_and_its_source` |
| A compressed SVG (svgz): a picture, no source button | `regress::an_svgz_is_a_picture` |
| Mermaid; where mermaid-cli is found on Windows | `mermaid::tests::*`, `mermaid::win::*` |
| A table selection stays with its table when another scrolls out of view | `regress::a_table_selection_stays_with_its_table` |
| A selection dragged over a table while editing: the table stays rendered until the button is let go (it opened as source under the pointer, moved the lines and closed again, at every frame) | `regress::a_drag_over_a_table_does_not_flicker` |
| A file open in the editor changed by another program is said above it (and in its tab), Reload reads it again and the note goes; its own save is no change; deleted, said too | `regress::the_editor_says_when_its_file_changed_on_disk` |
| A new weft's Files filter and palette start fuzzy (a missing setting too); an older settings.json's mode is read | `regress::a_new_wefts_searches_start_fuzzy` |
| Ctrl+V in a full-screen program (vim, nano) sends ^V to it, not a paste; Ctrl+Shift+V and Shift+Insert paste there; at a prompt Ctrl+V pastes | `regress::ctrl_v_is_a_full_screen_programs_own` |
| Ctrl+V with no text on the clipboard (egui drops the press, only the release comes): still vim's ^V (in its place among keys typed in the same frame) and copy mode's block, Ctrl let go first or not; at a prompt "nothing to paste" is said; after a paste that came, its release sends nothing more and leaves nothing behind; a v typed is a v; Shift+Delete is the key, not ^X | `regress::ctrl_v_works_whatever_is_copied` |
| Settings opens on Ctrl+, and closes on Esc; settings.json edited and not applied keeps it open | `regress::settings_opens_on_ctrl_comma_and_closes_on_esc` |
| A paste that would run line by line (no bracketed paste) is asked first: nothing typed until Enter (counted once seen), Esc pastes nothing; one meanwhile is not pasted and said; bracketed it pastes at once; switched off nothing is asked | `regress::a_paste_that_would_run_is_asked_first` |
| When a paste is asked about: a line break with no bracketed paste, or more than 5 KiB | `paste_ask::tests::a_paste_is_asked_about_when_it_would_run_or_flood` |
| Ctrl+V given to a full-screen program ("auto") with text copied: said once a run where pasting is | `regress::ctrl_v_given_to_a_full_screen_program_is_said_once` |
| Keyboard shortcuts: a click on a key opens its menu (who gets it, remove), Esc closes the menu only, the × removes; a key that types is not taken and says why; the search has the keyboard on opening | `regress::the_keys_window_asks_before_it_removes` |
| Toasts: kept while hovered, a click closes one, an error stays until clicked (notes make room first), a note goes | `regress::toasts_stay_while_read` |
| What toasts said is kept (300, the same in a row counted); errors and notes are new until looked at, "saved" is not | `notices::tests::notices_are_kept_and_counted` |
| Notifications: opened and closed by the status bar's bell, or by its command; what was said listed after its toast is gone, errors only, cleared | `notices::tests::the_notifications_window_lists_what_was_said` |
| Mac defaults: Alt+digit tabs are ⌘+digit, the composer is ⌘⇧., Ctrl is ⌘ (⌃Tab stays) | `ui_panels::commands::tests::a_mac_gets_its_own_keys` |
| A key that types (a letter, Shift+letter, Enter, an arrow) is not bound alone; F keys, Insert and Shift with a key that types no character (Shift+PageUp, Shift+Enter) can be | `ui_panels::commands::tests::a_key_that_types_is_not_bound_alone` |
| Each of weft's keys says who gets it in a terminal (settings "keys": a list, or each key with "weft"/"program"/"auto"): a key given to the program reaches it and its command does not run; paste's Ctrl+V is "auto" by default, "program" ^V at a prompt, "weft" a paste in vim; a key taken off paste is the program's; paste on F5 asks the clipboard; ⌘ keys stay weft's; outside a terminal the keys are weft's | `regress::each_key_says_who_gets_it_in_a_terminal` |
| Ctrl and ⌘ are two keys; a Mac's defaults have ⌘ for Ctrl (settings read as written); "Cmd+" read and written | `keys::tests::ctrl_and_cmd_are_two_keys`, `keys::tests::parse_and_label` |
| Table cells: letters, a cell, a block; Ctrl+C; the menu | `ui_panels::editor_ui::tests::a_table_selection_copies_letters_a_cell_or_a_block`, `regress::table_cells_select_and_copy` |
| Closing an unsaved file asks: save, drop, cancel, off | `regress::closing_an_unsaved_file_asks` |
| Saving then closing asks about what changed meanwhile; Cancel closes nothing later | `regress::saving_then_closing_asks_about_what_changed_meanwhile` |
| A save finds its file after a rename | `app::tests::a_save_finds_its_file_after_a_rename` |
| What waited for an agent that died fails, and says so (a save stayed "saving" for good) | `app::tests::what_waited_for_a_dead_agent_fails` |
| A terminal started again that gets into its host brings a dead agent back, at each start (Files stayed "agent offline" after a VPN dropped and came back) | `app::tests::a_terminal_that_gets_in_again_brings_the_agent_back` |
| Typed on while a save was on its way: still unsaved when the answer comes | `app::tests::a_save_answered_after_more_typing_leaves_the_file_unsaved` |
| A few laid-out files are kept, not every one ever opened | `regress::laid_out_files_are_not_kept_for_ever` |
| Esc closes the find bar | `regress::escape_closes_composer_search_and_find` |
| Editor find goes from the cursor (a word selected: that one; typed: the next after the cursor, round past the end; more typed: the same one) | `regress::editor_find_goes_from_the_cursor`, `editfind::tests::a_find_goes_from_the_cursor` |
| Find in the editor: the count with and without the case, Enter / Shift+Enter / F3 / Shift+F3 / the arrows step and go round, replace one and all (the file is then unsaved), a regex with groups, one that can't be read, no match | `regress::find_and_replace_in_the_editor` |
| Shift+F3 goes to the match before (it went to the next) | `regress::find_and_replace_in_the_editor` |
| The find bar fits a narrow editor: its × is inside the window, on the bar's line (it was past the edge) | `regress::find_and_replace_in_the_editor` |
| A file changed on disk since it was opened is not written over: Reload takes what is there, Overwrite what is here | `regress::a_file_changed_on_disk_is_not_written_over` |
| The editor's tabs: a click shows the file, × and a middle click close it, the menu closes to the right, the others, all | `regress::the_editor_tabs_switch_and_close` |
| Open memo…: by first line, found by text, opened by a click, deleted from the menu, New memo | `regress::the_memo_picker_lists_finds_and_deletes` |
| Table resize settles after 150 ms | none |

## Language servers

| What | Test |
|---|---|
| A server's messages read however its output is cut; columns in UTF-8/16/32 (Korean, emoji, \r\n and \r lines); paths as URIs and back (POSIX, a drive, UNC); a file's language; its project's folder; the conversation (initialize, settings by section, whole-text sync); its version as a number in the toolbar (rust-analyzer's, clangd's and gopls's JSON said at length); answers read (definitions, hover: a plain-text one with its marks escaped and its lines kept, diagnostics, a file's symbols: a tree as it is or a flat list made one by where each is) | `lsp::tests::*` |
| A server on this PC from start to end (and one that dies says so with its stderr); a program found on PATH | `lsp::tests::a_local_server_from_start_to_end`, `lsp::tests::a_servers_program_is_found` |
| Through the agent: the first program found started, messages in the order sent, stderr and end relayed, stopped, one stopped before its start came not left running, all ended with the agent; a file's project folder and lines of files read there | `lsp::tests::a_remote_server_through_the_agent` |
| Requests an agent took and never answered (it ended) each answered as failed | `host::tests::requests_an_agent_ended_on_are_answered` |
| A language's server as the settings make it (weft's table, arguments, a program, a host's own, off) | `lsp_app::tests::a_languages_server_is_as_the_settings_say` |
| Problems follow edits made after the server said them (moved, their line too; left be; cut to an edit over them) | `lsp_app::tests::problems_follow_the_text_as_it_is_edited` |
| A definition's file on Windows with its drive letter in capitals, as Files names it (one tab, not two) | `lsp_app::tests::a_windows_drive_letter_is_in_capitals` |
| A hover's code colored as the editor's (by the fence's language, else the file's: rustdoc's "ignore" is the file's), its fences (``` and ~~~, paired as the editor's markdown, one not closed going on to the end) and blank ends left out, the words around it in the text's color, CRLF and non-ASCII text | `lsp_app::tests::a_hover_colors_its_code` |
| A hover's markdown as read (clangd's): a heading bold and bigger, inline code in the code font without its marks, `---` a rule, list items with bullets or numbers (nested), a paragraph's lines run together (two spaces break them), a blank line a short gap, escapes as what they escape, bold and italic (not within a word), a quote's mark left out; Copy all gives the text as shown, a plain-text hover keeps its indent | `lsp_app::tests::a_hover_reads_as_markdown` |
| The Outline's rows: a folded symbol's children left out, filtered those found and what holds them (unfolded), the symbol a line is in (innermost), two of one name apart (folded, marked), the count | `ui_panels::side::outline::tests::the_outline_shows_its_tree` |
| A server that ends unasked started again with its file, 5 times in 3 minutes at most, then ended saying so; Restart counts anew | `regress::a_server_that_ends_is_started_again_five_times_at_most` |
| The editor with a server, here and through the agent: problems as the text changes, its settings given, the toolbar names it, definition (F12), back and forward (Ctrl+Alt+- / Ctrl+Shift+-), the right-click menu on the text (the cursor put on the word), the hover box kept while the pointer is over it and gone after it leaves or with Esc, sized by dragging its corner, its right or its bottom edge (that side only, kept in settings in columns and lines so it grows with the font, stopping at the screen's edge, Esc while held ends it, a double click sets it back), moved by its top (its size as it was, staying with the pointer elsewhere and on another word, Esc or a click off it closing it, a press held still not moving it, gone with another file, with or without a server), under the toolbar's menu, gone with a right click's menu, problem to problem (F8 / Shift+F8, round from the last), references in Search with their lines (Shift+F12), hover, the Outline (the palette's command: the symbols as a tree with what each is, a click to a symbol's name with the keyboard to the editor and Go back coming back, the symbol the cursor is in marked as it moves, folded and unfolded by its arrow, the filter, Down and Enter in it to the chosen one, Esc clearing it, the symbols after an edit and asked again of a server started again, why it is empty with no file); the keys are COMMANDS'; a change of settings ends only the servers whose own changed | `regress::the_editor_asks_a_language_server_on_this_pc`, `regress::the_editor_asks_a_language_server_through_the_agent` |
| No server found: the toolbar says why and how to get one; turned off for a language: none looked for | `regress::a_language_without_a_server_says_how_to_get_one` |
| A long hover (documentation) opens as big as it may: 120 columns by 36 lines of the editor's font within the window (it was held to egui's first 400 pixels high); some of it dragged over and right-clicked: its menu (the hover stays), Copy copies that | `regress::a_long_hover_is_shown_big_enough` |
| Text dragged over and right-clicked: Copy copies it, in a text field (the Files filter) and the editor (the right button's press undid the selection); in the editor a right click outside it puts the cursor there | `regress::a_selection_is_copied_from_the_right_click_menu` |
| The underline, the hover tooltip, Ctrl+click and the Settings page as drawn | to check by hand |

## Fonts, theme, security, records

| What | Test |
|---|---|
| Glyph advances follow the ink (no overlap) | `fontfix::tests::*`, `theme::tests::hangul_takes_its_width_in_text_runs`, `text_runs_stay_on_the_cell_grid` |
| No boxes for TUI symbols; Nerd icons | `theme::tests::tui_symbols_never_show_as_boxes`, `builtin_fonts_have_nerd_icons` |
| A font that can't be read falls back; only regular faces are offered; themes keep text readable; which theme a setting means | `theme::tests::unreadable_fonts_fall_back_to_the_default`, `only_regular_faces_are_offered`, `themes_keep_body_text_readable`, `resolve_choices` |
| Passwords in memory | `secret::tests::*`, `host::tests::askpass_answers`, `password_switches_agent_off_batch_mode` |
| A weft whose program file was deleted or moved while it ran says so on a password login, not ssh's "CreateProcessW failed error:2"; weft.bat / install.bat keep copies still running (checked by hand: a running copy can't be opened for writing) | `host::tests::askpass_gone_is_said` |
| A password login works with weft under a non-ASCII path on Windows (ssh started in weft's folder, `.\weft.exe` its askpass) | `host::tests::askpass_is_found_by_windows_openssh` |
| Records and history limits | `records::tests::*` |
| The theme menu: every theme offered, a click picks one, Follow system, closed by ×, Esc and a click elsewhere | `regress::the_theme_menu_picks_a_theme` |
| The Fonts window: built-in fonts, the filter, the terminal font and the icon font each from its tab, a file that is no font is said and the built-in one used | `regress::the_font_window_sets_fonts` |
| Privacy: what is kept and where, a rule switched off and on, Delete all commands, the passwords switch, Esc | `regress::the_privacy_window_keeps_and_deletes` |

## Errors and failures

Something that fails is said where it was asked, in weft's log too, and
nothing waits on it for good (docs/architecture.md 0.4).

| What | Test |
|---|---|
| A request with no answer fails at its deadline in the window that asked (a folder stops loading, a save says it failed); a late answer is only logged | `app::tests::a_request_without_an_answer_fails_at_its_deadline` |
| A closed window's search is stopped on its host | `app::tests::a_closed_windows_search_is_stopped` |
| A panic in this PC's backend is answered as an error, and the thread goes on | `host::tests::a_panic_is_answered_as_an_error` |
| A crash is said at the next start, once, with where; a damaged state.json too | `app::tests::a_crash_is_told_at_the_next_start`, `a_damaged_state_is_said` |
| A memo that can't be written is said once and asks before it closes; a save that fails after its tab closed is still said | `app::tests::a_memo_not_written_asks_before_it_closes`, `a_failed_save_of_a_closed_tab_is_said` |
| A device is not read as a file (unix); a file behind a folder with no right to it is an error, not gone (unix) | `host::tests::a_device_is_not_read`, `a_file_that_cannot_be_looked_at_is_not_gone` |
| A search whose grep writes many errors ends (its stderr read as it comes) | `host::tests::a_search_with_many_errors_ends` |
| Writing to a program that reads nothing does not hold the window | `pty::writing_to_a_program_that_reads_nothing_does_not_wait` |
| A hung mermaid renderer is ended at its limit | `mermaid::tests::a_renderer_that_hangs_is_ended` |
| A serial log that can't be written is said once | `serial_log::tests::a_log_not_written_is_said_once` |
| A broken font file is refused, not loaded | `theme::tests::a_broken_font_is_refused` |
| A link's percent-escapes take any text (no panic on a cut character) | `term::tests::percent_decode_takes_any_text` |

## The test tools themselves

| What | Test |
|---|---|
| The picture a frame is filled in as: shapes and text come out where they were put | `shot::tests::shapes_come_out_as_pixels` |
| Every test is named in this document | `doccheck::every_test_is_in_the_document`, `tests_are_found_in_source` |
| Measurements, run by hand (see Tools) | `regress::frame_times`, `scenes::scenes` |

## To check by hand

What no test here can see. The first is the one worth doing after changing how anything is drawn.

1. **Display test** (Help's link, the palette, or the ☰ menu): four test screens drawn with your font in the real window. Each says what to look for. The tests check the same screens in pixels, but with the fonts and the scale of the test, not your monitor's.
2. **Typing Korean** in the terminal and the editor (the IME's composition is the system's; tests feed its events, not the IME).
3. **Things that come from other programs**: files dropped from Explorer, copy and paste with other apps, a second monitor or another scale.
4. **Real hosts**: files and Procs over ssh, a serial port, X11 forwarding. (The agent's operations are run here by python; the wire to a real host is covered by the integration tests for listing and reading only.)
5. **Deleting on this PC** goes to the Recycle Bin, and Windows warns when something can't go there (tests delete for good: the bin is yours).
6. **After weft is closed, no `OpenConsole.exe` of its own is left** in Task Manager (the tests check the same path; `python tools/leak.py` counts them around a test run).
7. **install.bat / uninstall.bat**, and `weft --version` from a shell after installing. **install.sh / uninstall.sh** on a real Linux desktop and a Mac: that the menu entry or weft.app starts weft, with its data in `data/` beside it (`python tools/install_test.py` checks where every file goes, and that a weft built from older sources is refused, with a stand-in weft; it cannot open a window, nor make the macOS icon, which needs a Mac).
8. **How it feels**: typing latency, flicker, a resize. Frame times are measured without a GPU (`frame_times`); what a screen does with them is not.
9. **A conpty.dll of your own** (the `console_host` setting, or one beside weft.exe): the tests run on Windows' own; that a given one is loaded and used is checked by hand (About says which, and Task Manager shows OpenConsole.exe instead of conhost.exe).
10. **Linux and macOS**: CI runs the whole workspace on Ubuntu and macOS, real ssh to themselves (macOS, Ubuntu with bash 3.2 and 4.2 built), and the remote integration on Rocky 8, Debian 12 and Alpine (`.github/workflows/ci.yml`); changes are also run on Ubuntu in WSL. Tests start `python3` there (`python` on Windows).
    `.github/workflows/ci.yml` is to run it there on each push to main: the whole suite on Windows, macOS and Ubuntu; each of the three to itself over a real ssh (`host::loopback::over_ssh_where_one_is_given`, which runs only with `WEFT_TEST_SSH` set); and weft-core (the remote side: bootstrap, shells, agent) in Rocky Linux 8, Debian 12 and Alpine containers. Until it has run once, what it finds is not known.

## Tools

```
python tools/testdoc.py                                  # measure, and rewrite "In numbers" above
cargo test -p weft frame_times -- --ignored --nocapture  # how long a frame takes in heavy situations
cargo test -p weft scenes -- --ignored                   # eighteen screens as PNGs in target/shots/scenes
python tools/scenediff.py <folder a> <folder b>          # two sets of scenes, pixel by pixel
python tools/leak.py <test binary> [test filter]         # console hosts left behind by a run (Windows)
```

`scenes.rs` uses only what the test harness has had from its first
version, so it can be copied into an older checkout (with `shot.rs`) to
draw the same screens there and compare.
