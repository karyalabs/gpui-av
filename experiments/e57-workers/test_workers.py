import unittest

from workers import difference


class WorkerTests(unittest.TestCase):
    def test_aggregate_deltas_for_stable_threads(self):
        first = {"1": ("foreground", [1, 2, 3]),
                 "2": ("llvmpipe", [10, 11, 12]),
                 "3": ("llvmpipe", [2, 4, 6]),
                 "4": ("gone", [5, 0, 1]),
                 "5": ("old", [5, 0, 1])}
        last = {"1": ("foreground", [7, 8, 9]),
                "2": ("llvmpipe", [12, 14, 16]),
                "3": ("llvmpipe", [5, 5, 8]),
                "5": ("new", [8, 1, 3]),
                "6": ("late", [9, 9, 9])}
        self.assertEqual(difference(first, last),
                         {"foreground": [1, 6, 6, 6], "llvmpipe": [2, 5, 4, 6]})

    def test_counter_reset_or_truncation(self):
        for last in ([1, 0, 3], [3, 4]):
            with self.assertRaises(ValueError):
                difference({"1": ("worker", [1, 2, 3])}, {"1": ("worker", last)})
