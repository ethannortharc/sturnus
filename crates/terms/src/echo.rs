//! Words the deck types into a pane on its own are sent only once it has read them back, standing alone on one line
//! of that pane (`Terms::type_seen`; the deck has a session go on so after a usage limit). Typed blind, the words and
//! Enter went in after a draft the person left on the input line (the half sentence was sent with them; in a `!`
//! shell line, it ran), or into a picker or a menu the agent showed without telling any hook, where Enter chooses
//! whatever is highlighted.
//!
//! So the screen is read before (`before`), the words are typed with no Enter, the screen is read again (`after`),
//! and the two are judged here (`judge`): Enter only where the words stand alone; where they went in beside something
//! else, they are taken out again; where they did not show, nothing more is sent. Nothing here reads a terminal: the
//! two screens are text.

/// What the screen after typing says of the words typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Echo {
    /// Exactly one line holds them that did not hold them at its row before, they are on it once, and the line holds
    /// nothing else but one prompt mark right before them (`MARKS`) and what a box draws around it: Enter may be
    /// pressed.
    Alone,
    /// They show, but not so: beside anything else (a draft, were it one dash; a search field; a mark that is no
    /// prompt's), on a line wrapped from the one above, cut in two by a line's end, or on more than one line that
    /// did not hold them. They went in: they are to be taken out again.
    Mixed,
    /// No line holds them that did not before (a menu or a notice took the keys): nothing more is to be sent.
    NotShown,
}

/// SCREEN as lines of plain text: escape sequences (colours, cursor moves, titles) taken out, each line trimmed at
/// the right.
pub fn lines(screen: &str) -> Vec<String> {
    plain(screen)
        .split('\n')
        .map(|l| l.trim_end().to_string())
        .collect()
}

/// TEXT with its escape sequences taken out, and every other control character but the line break: CSI (`ESC [`
/// to its final byte), OSC, DCS, SOS, PM and APC (to their BEL or `ESC \`), and the short ones (`ESC` and what makes
/// it up). A tab is a space.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\u{1b}' => match it.next() {
                Some('[') => {
                    // (parameters and what goes between, to the final byte)
                    for x in it.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&x) {
                            break;
                        }
                    }
                }
                Some(']' | 'P' | 'X' | '^' | '_') => {
                    // (a string, to BEL or ESC \)
                    while let Some(x) = it.next() {
                        if x == '\u{7}' {
                            break;
                        }
                        if x == '\u{1b}' && it.peek() == Some(&'\\') {
                            it.next();
                            break;
                        }
                    }
                }
                Some(x) if ('\u{20}'..='\u{2f}').contains(&x) => {
                    // (ESC, what goes between, and a final one: `ESC ( B`)
                    while it.next_if(|y| ('\u{20}'..='\u{2f}').contains(y)).is_some() {}
                    it.next();
                }
                _ => {}
            },
            '\n' => out.push('\n'),
            '\t' => out.push(' '),
            // (C1 controls and the rest of C0 are no text)
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// What became of WORDS typed into a pane, by its screen BEFORE they were typed and AFTER (see `Echo`). Lines are
/// compared row by row: a line that held them as often before (an earlier turn's words, higher up) is not counted.
pub fn judge(before: &str, after: &str, words: &str) -> Echo {
    let words = words.trim();
    if words.is_empty() {
        return Echo::NotShown;
    }
    let (b, a) = (lines(before), lines(after));
    let times = |l: &str| l.matches(words).count();
    let new: Vec<&String> = a
        .iter()
        .enumerate()
        .filter(|(i, l)| times(l) > b.get(*i).map_or(0, |x| times(x)))
        .map(|(_, l)| l)
        .collect();
    match new.as_slice() {
        [] if cut(&b, &a, words) => Echo::Mixed,
        [] => Echo::NotShown,
        [line] if alone(line, words) => Echo::Alone,
        _ => Echo::Mixed,
    }
}

/// The marks an agent's line of input begins with (Claude Code's, Codex's). Any other before the words is something
/// else: a question's `?`, a pager's `:`, a field's name, and the marks that make the line something else in an
/// agent's input (Claude Code's `!`, a shell command; `#`, a note to its memory; `/`, a command; `@`, a file).
pub const MARKS: [char; 3] = ['>', '\u{276f}', '\u{203a}'];

/// Whether C is of what stands around a line of input and is none of it: a space, or a piece of a line drawn on the
/// screen.
fn frame(c: char) -> bool {
    c.is_whitespace() || drawn(c)
}

/// Whether WORDS show in A cut in two by a line's end where they did not in B (a draft that filled the line, a narrow
/// pane): one part ends a line and the other begins the next, spaces and what a box draws aside.
fn cut(b: &[String], a: &[String], words: &str) -> bool {
    let at = |l: &[String], i: usize| {
        let (Some(x), Some(y)) = (l.get(i), l.get(i + 1)) else {
            return false;
        };
        let (x, y) = (x.trim_end_matches(frame), y.trim_start_matches(frame));
        words
            .char_indices()
            .skip(1)
            .any(|(k, _)| x.ends_with(&words[..k]) && y.starts_with(&words[k..]))
    };
    (0..a.len()).any(|i| at(a, i) && !at(b, i))
}

/// How many presses of the backspace key take WORDS out of a line of input again: one for each character as a person
/// counts them. What only changes the one before it is none: a combining mark, a variation selector, a skin tone, a
/// tag, a joiner and the picture joined on, the second of a flag's two letters. Where an agent's input takes these
/// otherwise the count is too low, not too high: a piece of the words left standing is seen and said
/// (`Typed::Mixed(false)`); a character of the person's own taken out would not be.
pub fn strokes(words: &str) -> usize {
    let (mut n, mut joined, mut flag) = (0, false, false);
    for c in words.chars() {
        let u = u32::from(c);
        if u == 0x200d {
            (joined, flag) = (true, false);
            continue;
        }
        if unicode_normalization::char::is_combining_mark(c)
            || (0x1f3fb..=0x1f3ff).contains(&u)
            || (0xe0020..=0xe007f).contains(&u)
        {
            continue;
        }
        if std::mem::take(&mut joined) {
            continue;
        }
        let letter = (0x1f1e6..=0x1f1ff).contains(&u);
        if letter && std::mem::take(&mut flag) {
            continue;
        }
        flag = letter;
        n += 1;
    }
    n
}

/// Whether WORDS stand alone on LINE: on it once; after them nothing but spaces and what a box draws; before them,
/// those aside, one prompt mark and no more (`MARKS`), and it right before them (a line wrapped from the one above has
/// a box's line there, or nothing). So a draft of one dash or three dots is a draft, and a line that begins with any
/// other mark is not an agent's line of input.
fn alone(line: &str, words: &str) -> bool {
    let mut at = line.match_indices(words);
    let (Some((i, _)), None) = (at.next(), at.next()) else {
        return false;
    };
    let (left, right) = (&line[..i], &line[i + words.len()..]);
    let mut marks = left.chars().filter(|c| !frame(*c));
    right.chars().all(frame)
        && matches!((marks.next(), marks.next()), (Some(m), None) if MARKS.contains(&m))
        && left
            .trim_end()
            .chars()
            .next_back()
            .is_some_and(|c| MARKS.contains(&c))
}

/// Whether C is a piece of a line drawn on the screen (a box's, a block's, a bar's) rather than a mark.
fn drawn(c: char) -> bool {
    ('\u{2500}'..='\u{259f}').contains(&c) || c == '|'
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen of LINES, as a terminal gives it (lines joined by line breaks, padded at the right).
    fn screen(lines: &[&str]) -> String {
        lines
            .iter()
            .map(|l| format!("{l:<40}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn an_empty_input_line_takes_the_words_alone() {
        // (a prompt mark and nothing after it; with a dim placeholder the typing replaces; in a box; with colours)
        for (before, after) in [
            (vec!["  done.", "", "> "], vec!["  done.", "", "> continue"]),
            (
                vec!["  done.", "\u{1b}[2m> Try \"fix lint errors\"\u{1b}[0m"],
                vec!["  done.", "> continue"],
            ),
            (
                vec![
                    "╭────────────╮",
                    "│ >          │",
                    "╰────────────╯",
                    "  ? for shortcuts",
                ],
                vec![
                    "╭────────────╮",
                    "│ > continue │",
                    "╰────────────╯",
                    "  ? for shortcuts",
                ],
            ),
            (
                vec!["› Ask Codex to do anything", "", "  100% context left"],
                vec!["\u{1b}[1m›\u{1b}[0m continue", "", "  98% context left"],
            ),
        ] {
            assert_eq!(
                judge(&screen(&before), &screen(&after), "continue"),
                Echo::Alone,
                "{after:?}"
            );
        }
    }

    #[test]
    fn a_draft_or_a_search_field_is_no_place_to_press_enter() {
        for (before, after) in [
            // (a draft left on the input line)
            (vec!["> half a sen"], vec!["> half a sencontinue"]),
            (vec!["> fix the "], vec!["> fix the continue"]),
            // (a search field)
            (
                vec!["  history", "Search: "],
                vec!["  history", "Search: continue"],
            ),
            (vec!["bck-i-search: _"], vec!["bck-i-search: continue_"]),
            // (Claude Code's shell line, its note to memory, a command, a file)
            (vec!["! "], vec!["! continue"]),
            (vec!["# "], vec!["# continue"]),
            (vec!["> /"], vec!["> /continue"]),
            (vec!["> @"], vec!["> @continue"]),
            // (twice: the person had typed the same words)
            (vec!["> continue"], vec!["> continuecontinue"]),
            // (in Chinese, after a draft)
            (vec!["> 先看一下"], vec!["> 先看一下继续"]),
            // (a draft of no letter and no digit is a draft)
            (vec!["> -"], vec!["> -continue"]),
            (vec!["> ..."], vec!["> ...continue"]),
            (vec!["> ? "], vec!["> ? continue"]),
            (vec!["> $("], vec!["> $(continue"]),
            (vec!["> ("], vec!["> (continue)"]),
            (vec!["> "], vec!["> continue …"]),
            // (a line that begins with a mark no agent's input has: a pager's, a question's, a shell's)
            (vec![":"], vec![":continue"]),
            (vec!["? "], vec!["? continue"]),
            (vec!["$ "], vec!["$ continue"]),
            (vec!["Overwrite? [y/N] "], vec!["Overwrite? [y/N] continue"]),
            (vec!["= "], vec!["= continue"]),
        ] {
            let words = if after[after.len() - 1].contains('继') {
                "继续"
            } else {
                "continue"
            };
            assert_eq!(
                judge(&screen(&before), &screen(&after), words),
                Echo::Mixed,
                "{after:?}"
            );
        }
    }

    #[test]
    fn a_line_wrapped_from_the_one_above_is_not_alone() {
        // (a draft that filled the line: the words begin the next one, with nothing, spaces or the box's line
        // before them)
        for (before, after) in [
            (
                vec![
                    "> a draft that runs to the end of its line",
                    "",
                    "  ? for shortcuts",
                ],
                vec![
                    "> a draft that runs to the end of its line",
                    "continue",
                    "  ? for shortcuts",
                ],
            ),
            (
                vec![
                    "> a draft that runs to the end of its line",
                    "  ? for shortcuts",
                ],
                vec![
                    "> a draft that runs to the end of its line",
                    "  continue",
                    "  ? for shortcuts",
                ],
            ),
            (
                vec![
                    "│ > a draft that runs to the end │",
                    "╰─────────────────────────────────╯",
                ],
                vec![
                    "│ > a draft that runs to the end │",
                    "│   continue                      │",
                ],
            ),
            (
                vec!["▌ a draft that runs to the end", "▌"],
                vec!["▌ a draft that runs to the end", "▌ continue"],
            ),
        ] {
            assert_eq!(
                judge(&screen(&before), &screen(&after), "continue"),
                Echo::Mixed,
                "{after:?}"
            );
        }
        // (and the words cut in two by the line's end: no line holds them whole, and they went in all the same)
        for (before, after, words) in [
            (
                vec!["> a draft that runs to the end of its l", ""],
                vec!["> a draft that runs to the end of its lcontin", "ue"],
                "continue",
            ),
            (
                vec![
                    "│ > a draft that runs to the end │",
                    "│                                 │",
                ],
                vec![
                    "│ > a draft that runs to the endc │",
                    "│   ontinue                       │",
                ],
                "continue",
            ),
            (
                vec!["> 先看一下这个", ""],
                vec!["> 先看一下这个继", "续"],
                "继续",
            ),
        ] {
            assert_eq!(
                judge(&screen(&before), &screen(&after), words),
                Echo::Mixed,
                "{after:?}"
            );
        }
        // (cut so before they were typed, higher up: not theirs)
        let old = ["  and then contin", "ue with the rest", "", "Pick one:"];
        assert_eq!(
            judge(&screen(&old), &screen(&old), "continue"),
            Echo::NotShown
        );
    }

    #[test]
    fn as_many_backspaces_as_a_person_counts_characters() {
        for (words, n) in [
            ("continue", 8),
            ("继续", 2),
            ("go on", 5),
            // (a letter with a mark put on it; a picture with a skin tone; with a variation selector)
            ("re\u{301}sume\u{301}", 6),
            ("ok \u{1f44d}\u{1f3fd}", 4),
            ("\u{2764}\u{fe0f}", 1),
            // (pictures joined into one; a flag's two letters, and two flags)
            ("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}", 1),
            ("\u{1f469}\u{200d}\u{2764}\u{fe0f}\u{200d}\u{1f468}", 1),
            ("\u{1f1e8}\u{1f1f3}", 1),
            ("\u{1f1e8}\u{1f1f3}\u{1f1e9}\u{1f1ea}", 2),
            ("", 0),
        ] {
            assert_eq!(strokes(words), n, "{words:?}");
        }
    }

    #[test]
    fn a_menu_that_does_not_change_or_takes_the_keys_shows_nothing() {
        let menu = [
            "  Resume a conversation",
            "❯ 1. fix the build     2 hours ago",
            "  2. write the docs    yesterday",
            "  Esc to cancel",
        ];
        assert_eq!(
            judge(&screen(&menu), &screen(&menu), "continue"),
            Echo::NotShown
        );
        // (a filter that shows the keys typed is a field: taken out again)
        let mut filtered = menu.to_vec();
        filtered[0] = "  Resume a conversation  Filter: continue";
        assert_eq!(
            judge(&screen(&menu), &screen(&filtered), "continue"),
            Echo::Mixed
        );
        // (a notice that waits for Enter)
        let notice = ["  Your limit has reset.", "  Press Enter to continue…"];
        assert_eq!(
            judge(&screen(&notice), &screen(&notice), "continue"),
            Echo::NotShown
        );
    }

    #[test]
    fn the_words_higher_up_from_an_earlier_turn_are_not_counted() {
        let before = screen(&["> continue", "  Going on with the build.", "", "> "]);
        let after = screen(&["> continue", "  Going on with the build.", "", "> continue"]);
        assert_eq!(judge(&before, &after, "continue"), Echo::Alone);
        // (the screen moved meanwhile: two lines hold them that did not at their rows before)
        let moved = screen(&["  Going on with the build.", "> continue", "", "> continue"]);
        assert_eq!(judge(&before, &moved, "continue"), Echo::Mixed);
    }

    #[test]
    fn words_in_chinese_stand_alone_as_any() {
        assert_eq!(
            judge(&screen(&["> "]), &screen(&["> 继续"]), "继续"),
            Echo::Alone
        );
        assert_eq!(
            judge(
                &screen(&["› 输入你的问题"]),
                &screen(&["› 继续做完"]),
                "继续"
            ),
            Echo::Mixed
        );
    }

    #[test]
    fn escape_sequences_are_no_text() {
        assert_eq!(
            lines(
                "\u{1b}[38;2;1;2;3m> \u{1b}[0mcontinue\u{1b}]0;title\u{7}  \r\n\u{1b}(Bnext\u{1b}P1;2\u{1b}\\"
            ),
            vec!["> continue".to_string(), "next".to_string()]
        );
        assert_eq!(judge("", "", "  "), Echo::NotShown);
    }
}
