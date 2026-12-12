import unittest

from scripts.uat.drive_parity import compare, normalise


class DriveParityTests(unittest.TestCase):
    def test_normalise_strips_bucket_prefix_and_slashes(self):
        self.assertEqual(
            normalise("pragmatismo.gbai/Proposals/a.pdf"),
            "Proposals/a.pdf",
        )
        self.assertEqual(normalise("/Proposals/a.pdf"), "Proposals/a.pdf")
        self.assertEqual(normalise("Proposals\\a.pdf"), "Proposals/a.pdf")

    def test_compare_reports_missing_and_extra(self):
        result = compare(
            ["pragmatismo.gbai/a.pdf", "pragmatismo.gbai/b.docx"],
            ["a.pdf", "c.xlsx"],
        )
        self.assertEqual(result["legacy"], 2)
        self.assertEqual(result["gb"], 2)
        self.assertEqual(result["overlap"], 1)
        self.assertEqual(result["missing_paths"], ["b.docx"])
        self.assertEqual(result["extra_paths"], ["c.xlsx"])

    def test_duplicate_paths_are_counted_once(self):
        result = compare(["a.pdf", "a.pdf"], ["a.pdf"])
        self.assertEqual(result["legacy"], 1)
        self.assertEqual(result["overlap"], 1)
        self.assertEqual(result["missing"], 0)


if __name__ == "__main__":
    unittest.main()
