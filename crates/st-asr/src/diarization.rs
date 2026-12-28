/// Lightweight online speaker clusterer for real-time diarization (#72, #94).
/// Accepts normalized speaker embedding vectors (from WeSpeaker / 3D-Speaker ONNX or acoustic MFCC fallback)
/// and assigns stable `SPEAKER_00`, `SPEAKER_01`, ... labels via online cosine similarity clustering.
#[derive(Debug, Clone)]
pub struct OnlineSpeakerClusterer {
    centroids: Vec<(String, Vec<f32>, usize)>,
    similarity_threshold: f32,
    max_speakers: usize,
    last: Option<usize>,
}

impl OnlineSpeakerClusterer {
    pub fn new(similarity_threshold: f32, max_speakers: usize) -> Self {
        Self {
            centroids: Vec::new(),
            similarity_threshold: similarity_threshold.clamp(0.1, 0.99),
            max_speakers: max_speakers.max(1),
            last: None,
        }
    }

    pub fn reset(&mut self) {
        self.centroids.clear();
        self.last = None;
    }

    /// Assign an incoming audio segment's embedding to an existing or newly created speaker ID.
    pub fn assign(&mut self, embedding: &[f32]) -> String {
        self.assign_turn(embedding, false)
    }

    /// A sustained Pyannote change rules out the immediately preceding
    /// speaker. Keep matching earlier speakers by their acoustic signatures.
    pub fn assign_turn(&mut self, embedding: &[f32], changed: bool) -> String {
        if embedding.is_empty() {
            return "SPEAKER_00".into();
        }
        let norm_emb = l2_normalize(embedding);

        let mut best_idx = None;
        let mut best_sim = -1.0f32;
        for (idx, (_, centroid, _)) in self.centroids.iter().enumerate() {
            if changed && self.max_speakers > 1 && Some(idx) == self.last {
                continue;
            }
            let sim = cosine_similarity(&norm_emb, centroid);
            if sim > best_sim {
                best_sim = sim;
                best_idx = Some(idx);
            }
        }

        if let Some(idx) = best_idx {
            if best_sim >= self.similarity_threshold || self.centroids.len() >= self.max_speakers {
                let (id, centroid, count) = &mut self.centroids[idx];
                *count += 1;
                let w = 1.0 / *count as f32;
                for (c, &v) in centroid.iter_mut().zip(norm_emb.iter()) {
                    *c = *c * (1.0 - w) + v * w;
                }
                *centroid = l2_normalize(centroid);
                self.last = Some(idx);
                return id.clone();
            }
        }

        let id = format!("SPEAKER_{:02}", self.centroids.len());
        self.last = Some(self.centroids.len());
        self.centroids.push((id.clone(), norm_emb, 1));
        id
    }

    /// Fast spectral-centroid / zero-crossing / pitch-band acoustic proxy vector when ONNX embedding
    /// weights haven't been downloaded yet — gives basic 2-speaker separation out of the box.
    pub fn quick_acoustic_signature(pcm_16khz: &[f32]) -> Vec<f32> {
        if pcm_16khz.len() < 256 {
            return vec![1.0, 0.0, 0.0, 0.0];
        }
        let mut zcr = 0.0f32;
        let mut energy = 0.0f32;
        let mut diff_energy = 0.0f32;
        for w in pcm_16khz.windows(2) {
            if (w[0] >= 0.0) != (w[1] >= 0.0) {
                zcr += 1.0;
            }
            energy += w[0] * w[0];
            let d = w[1] - w[0];
            diff_energy += d * d;
        }
        let n = pcm_16khz.len() as f32;
        let rms = (energy / n).sqrt();
        let hf_ratio = (diff_energy / (energy + 1e-6)).sqrt();
        l2_normalize(&[zcr / n, rms, hf_ratio, 0.25])
    }
}

fn l2_normalize(v: &[f32]) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm <= 1e-8 {
        return v.to_vec();
    }
    v.iter().map(|x| x / norm).collect()
}

fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_distinguish_similar_voices_and_respect_the_speaker_limit() {
        let mut c = OnlineSpeakerClusterer::new(0.8, 2);
        let voice = [1., 0.];
        let a = c.assign(&voice);
        assert_ne!(a, c.assign_turn(&voice, true));
        assert_eq!(a, c.assign_turn(&voice, true));
        let mut one = OnlineSpeakerClusterer::new(0.8, 1);
        assert_eq!(one.assign(&voice), one.assign_turn(&voice, true));
    }

    #[test]
    fn clusters_distinct_speakers() {
        let mut c = OnlineSpeakerClusterer::new(0.8, 4);
        let s1 = c.assign(&[1.0, 0.0, 0.0]);
        let s1_again = c.assign(&[0.98, 0.05, 0.0]);
        let s2 = c.assign(&[0.0, 1.0, 0.0]);
        assert_eq!(s1, "SPEAKER_00");
        assert_eq!(s1_again, "SPEAKER_00");
        assert_eq!(s2, "SPEAKER_01");
    }
}
