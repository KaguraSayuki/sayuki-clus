from __future__ import annotations

import tempfile
from pathlib import Path
import unittest

from sayuki_clus.isostat import cluster_frames
from sayuki_clus.xyz import parse_comment, read_xyz


SAMPLE_XYZ = """2
0 1 E=-1.000000
H 0.0 0.0 0.0
H 0.0 0.0 1.0
2
0 1 E=-0.999999
H 0.0 0.0 0.0
H 0.0 0.0 1.02
2
0 1 E=-0.990000
H 0.0 0.0 0.0
H 0.0 0.0 1.0
2
0 1 E=-0.999000
H 0.0 0.0 0.0
H 0.0 0.0 1.3
"""


class IsostatTests(unittest.TestCase):
    def test_comment_energy_variants(self) -> None:
        energy, charge, multiplicity, _ = parse_comment("0 1 Energy = -40.125 a.u.")
        self.assertEqual(charge, 0)
        self.assertEqual(multiplicity, 1)
        self.assertAlmostEqual(energy or 0.0, -40.125)

    def test_distance_energy_clustering(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "isomers.xyz"
            path.write_text(SAMPLE_XYZ, encoding="utf-8")
            frames = read_xyz(path)

        result = cluster_frames(frames, geom_threshold=0.1, energy_threshold_kcal=0.25, temperature=298.15)

        self.assertEqual(result.input_count, 4)
        self.assertEqual(len(result.clusters), 3)
        self.assertEqual(result.clusters[0].count, 2)
        self.assertEqual(result.clusters[0].representative.source_index, 1)
        self.assertLess(result.stats[0].delta_e_kcal, 1e-9)
        self.assertIsNotNone(result.stats[0].boltzmann_weight)


if __name__ == "__main__":
    unittest.main()
