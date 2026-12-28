use ort::{session::Session, value::Tensor};

// Metadata from the sherpa-onnx Pyannote segmentation 3.0 export, at 16 kHz.
const WINDOW: usize = 160_000;
const SHIFT: usize = 270;
const FIELD: usize = 991;
const MIN_TURN: usize = 8_000;

/// Require sustained single-speaker evidence on each side. Silence (0) and
/// overlapping speech (4..=6) are ambiguous, not new speaker identities.
fn changes(classes: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut previous = None;
    let mut candidate = 0;
    let mut count = 0;
    let mut result = Vec::new();
    for (frame, class) in classes.enumerate() {
        if class != candidate {
            candidate = class;
            count = 0;
        }
        if !(1..=3).contains(&class) {
            continue;
        }
        count += 1;
        if count < 12 {
            continue;
        }
        let center = frame * SHIFT + FIELD / 2;
        if let Some((last, end)) = previous
            && last != class
        {
            result.push((end + center - 11 * SHIFT) / 2);
        }
        previous = Some((class, center));
    }
    result
}

pub(super) fn boundaries(session: &mut Session, pcm: &[f32]) -> Result<Vec<usize>, String> {
    let mut cuts = Vec::new();
    if pcm.len() < MIN_TURN * 2 {
        return Ok(cuts);
    }
    // Overlap windows by two seconds so a change near a seam is visible.
    for start in (0..pcm.len()).step_by(WINDOW - 32_000) {
        let end = (start + WINDOW).min(pcm.len());
        let mut samples = pcm[start..end].to_vec();
        samples.resize(WINDOW, 0.);
        let x = Tensor::from_array(([1, 1, WINDOW], samples)).map_err(|e| e.to_string())?;
        let out = session
            .run(ort::inputs!["x"=>x])
            .map_err(|e| e.to_string())?;
        let (shape, y) = out
            .get("y")
            .ok_or("Missing Pyannote scores")?
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        if shape.last() != Some(&7) || y.is_empty() {
            return Err("Expected seven Pyannote classes".into());
        }
        let classes = y
            .chunks_exact(7)
            .take((end - start).saturating_sub(FIELD) / SHIFT + 1)
            .map(|row| {
                (0..7)
                    .max_by(|&i, &j| row[i].total_cmp(&row[j]))
                    .unwrap_or_default()
            });
        for cut in changes(classes) {
            if start > 0 && cut < 16_000 || end < pcm.len() && cut >= WINDOW - 16_000 {
                continue;
            }
            let at = start + cut;
            if at >= cuts.last().copied().unwrap_or(0) + MIN_TURN && at + MIN_TURN <= pcm.len() {
                cuts.push(at);
            }
        }
        if end == pcm.len() {
            break;
        }
    }
    Ok(cuts)
}

pub(super) fn split(offset: u64, pcm: Vec<f32>, cuts: Vec<usize>) -> Vec<(u64, Vec<f32>)> {
    if cuts.is_empty() {
        return vec![(offset, pcm)];
    }
    let mut from = 0;
    cuts.into_iter()
        .chain([pcm.len()])
        .map(|end| {
            let part = (offset + from as u64 / 16, pcm[from..end].to_vec());
            from = end;
            part
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlap_and_brief_flips_do_not_duplicate_or_drop_samples() {
        let classes = [
            vec![1; 40],
            vec![2; 3],
            vec![1; 14],
            vec![4; 8],
            vec![2; 40],
        ]
        .concat();
        let cuts = changes(classes.into_iter());
        assert_eq!(cuts.len(), 1);
        let pcm: Vec<_> = (0..32000).map(|n| n as f32).collect();
        let parts = split(350, pcm.clone(), cuts);
        assert_eq!(parts[1].0, 350 + parts[0].1.len() as u64 / 16);
        assert_eq!(parts.into_iter().flat_map(|p| p.1).collect::<Vec<_>>(), pcm);
    }
}
