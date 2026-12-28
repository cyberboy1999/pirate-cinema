import unittest

from check_frame_order import Sample, check_order


class PresentedFrameOrderTest(unittest.TestCase):
    def compare(self, frames, seeks=(), margins=None):
        margins = margins if margins is not None else [20] * len(frames)
        samples = [Sample(index / 25, frame, margin)
                   for index, (frame, margin) in enumerate(zip(frames, margins))]
        return check_order(samples, 450, 7, seeks)

    def test_stale_frame_between_forward_frames(self):
        compared, reversals = self.compare([359, 345, 361, 375, 360, 377])
        self.assertEqual(compared, 5)
        self.assertEqual([(a.frame, b.frame, step) for a, b, step in reversals],
                         [(359, 345, -14), (375, 360, -15)])

    def test_forward_gaps_repeats_and_loop_wrap(self):
        self.assertEqual(self.compare([443, 447, 447, 1, 5]), (4, []))

    def test_seek_window_only_excludes_intersecting_pairs(self):
        compared, reversals = self.compare([168, 169, 40, 42, 30, 45], seeks=[(0.06, 0.08)])
        self.assertEqual(compared, 3)
        self.assertEqual([step for _, _, step in reversals], [-12])

    def test_low_confidence_does_not_create_a_candidate(self):
        self.assertEqual(self.compare([30, 12, 32, 33], margins=[20, 2, 20, 20]), (1, []))

    def test_recorder_timestamps_must_increase(self):
        with self.assertRaises(ValueError):
            check_order([Sample(1, 20, 8), Sample(1, 21, 8)], 450, 7, [])


if __name__ == "__main__":
    unittest.main()
