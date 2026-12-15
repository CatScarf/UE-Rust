/// Tune the sliding-window hop size for a desired analysis hop.
pub fn tune_sliding_window_hop_size(
    in_analysis_hop_frames: i32,
    in_window_frames: i32,
) -> (i32, i32) {
    if in_analysis_hop_frames <= 0 || in_window_frames <= 0 {
        return (0, 0);
    }
    let mut min_sliding_window_hop_frames = (in_window_frames / 4).max(1);
    if min_sliding_window_hop_frames > in_analysis_hop_frames {
        min_sliding_window_hop_frames = in_analysis_hop_frames;
    }
    let mut max_sliding_window_hop_frames = ((3 * in_window_frames) / 4).max(1);
    if max_sliding_window_hop_frames > in_analysis_hop_frames {
        max_sliding_window_hop_frames = in_analysis_hop_frames;
    }
    let mut best_window_hop_frames = -1;
    let mut best_analysis_hop_windows = -1;
    let mut best_mismatch = in_analysis_hop_frames + 2;
    for candidate_window_hop_frames in min_sliding_window_hop_frames..=max_sliding_window_hop_frames
    {
        let candidate_analysis_hop_windows = in_analysis_hop_frames / candidate_window_hop_frames;
        let candidate_mismatch = (in_analysis_hop_frames
            - candidate_window_hop_frames * candidate_analysis_hop_windows)
            .abs();
        if candidate_mismatch < best_mismatch {
            best_mismatch = candidate_mismatch;
            best_window_hop_frames = candidate_window_hop_frames;
            best_analysis_hop_windows = candidate_analysis_hop_windows;
        }
    }
    (best_window_hop_frames, best_analysis_hop_windows)
}
