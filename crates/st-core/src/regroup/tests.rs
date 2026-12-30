use super::*;
use crate::Word;
const LIMITS: Limits = Limits {
    words: 2,
    duration_ms: 6000,
    join_gap_ms: Some(250),
};

#[test]
fn timed_words_keep_their_boundaries_and_both_languages() {
    let mut original = Segment::new(100, 4000, "One two, three four.");
    original.translated_text = Some("Uno dos, tres cuatro.".into());
    original.speaker_id = Some("Alice".into());
    original.words = ["One", "two", "three", "four"]
        .into_iter()
        .zip([100, 650, 1300, 3000])
        .map(|(word, start_ms)| Word {
            word: word.into(),
            start_ms,
            end_ms: start_ms + 300,
            probability: 1.,
            speaker_id: None,
        })
        .collect();
    let result = LIMITS.preview(std::slice::from_ref(&original));
    assert_eq!(
        (result.splits, result.bilingual, result.estimated),
        (1, 1, 0)
    );
    let (a, b) = (&result.cues[0], &result.cues[1]);
    assert_eq!((a.id, a.start_ms, a.end_ms), (original.id, 100, 1300));
    assert_ne!(a.id, b.id);
    assert_eq!(b.speaker_id, original.speaker_id);
    assert_eq!((b.start_ms, b.end_ms), (1300, 4000));
    assert_eq!(a.text, "One two,");
    assert_eq!(b.text, "three four.");
    assert_eq!(a.translated_text.as_deref(), Some("Uno dos,"));
    assert_eq!(b.translated_text.as_deref(), Some("tres cuatro."));
    assert_eq!([a.words.clone(), b.words.clone()].concat(), original.words);
    original.text = "Different text with edits".into();
    let result = LIMITS.preview(&[original]);
    assert_eq!(result.estimated, 1);
    assert_eq!(result.cues[0].end_ms, 2050);
}

#[test]
fn joining_respects_pauses_styles_speakers_and_both_locks() {
    let a = Segment::new(0, 600, "one");
    let b = Segment::new(750, 1100, "two");
    let run = |b: &Segment| LIMITS.preview(&[a.clone(), b.clone()]);
    let result = run(&b);
    assert_eq!(result.joins, 1);
    assert_eq!(result.cues[0].text, "one two");
    assert_eq!(result.cues[0].end_ms, 1100);
    for changed in [
        Segment {
            speaker_id: Some("other".into()),
            ..b.clone()
        },
        Segment {
            style: Some(Default::default()),
            ..b.clone()
        },
        Segment {
            start_ms: 550,
            ..b.clone()
        },
        Segment {
            start_ms: 900,
            ..b.clone()
        },
        Segment {
            text_locked: true,
            ..b.clone()
        },
        Segment {
            translation_locked: true,
            ..b.clone()
        },
    ] {
        assert_eq!(run(&changed).cues, vec![a.clone(), changed]);
    }
    let locked = Segment {
        translation_locked: true,
        ..Segment::new(0, 5000, "a b c d")
    };
    assert_eq!(LIMITS.preview(std::slice::from_ref(&locked)).cues, [locked]);
}

#[test]
fn unspaced_scripts_and_estimated_durations_preserve_text() {
    let original = Segment::new(500, 6500, "き\u{3099}ょうは、晴れ。");
    let result = Limits {
        words: 30,
        duration_ms: 2000,
        ..LIMITS
    }
    .preview(std::slice::from_ref(&original));
    assert_eq!(result.estimated, 1);
    assert_eq!(result.cues.len(), 3);
    assert_eq!(result.cues[0].text, "き\u{3099}ょ");
    assert_eq!(
        result
            .cues
            .iter()
            .map(|s| s.text.as_str())
            .collect::<String>(),
        original.text
    );
    assert_eq!(result.cues[0].start_ms, 500);
    assert_eq!(result.cues.last().unwrap().end_ms, 6500);
    assert!(result.cues.windows(2).all(|p| p[0].end_ms == p[1].start_ms));
}

#[test]
fn balances_trailing_fragments_and_prefers_clause_boundaries() {
    let limits = Limits {
        words: 10,
        ..LIMITS
    };
    let cue = Segment::new(
        0,
        5000,
        "one two three four five six seven eight nine ten eleven",
    );
    let result = limits.preview(&[cue.clone()]);
    assert_eq!(result.cues[0].text, "one two three four five six");
    let cue = Segment {
        text: cue.text.replace("five", "five,"),
        ..cue
    };
    let result = limits.preview(&[cue]);
    assert_eq!(result.cues[0].text, "one two three four five,");
}
