import unittest
from diagnose import STAGES, validate


class Attribution(unittest.TestCase):
    def test_exact_partition(self):
        counts = dict(zip(STAGES, range(6)))
        self.assertEqual(validate(dict(frame_drops=counts, dropped=15)), list(range(6)))

    def test_corrupt_partition(self):
        counts = dict.fromkeys(STAGES, 0)
        for data in [dict(counts, copy=-1, sink=1), dict(counts, extra=0),
                     dict(counts, decoder=False), dict(counts, replaced=1), {}]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                validate(dict(frame_drops=data, dropped=0))
