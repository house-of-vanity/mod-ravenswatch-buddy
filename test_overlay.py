import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from overlay import read_snapshot, render


class SnapshotTests(unittest.TestCase):
    def test_registration_count_is_not_inventory_size(self):
        for key in ("item_registrations", "item_count"):
            self.assertIn("Item registrations  4", render({key: 4}))

    def test_collector_lifecycle(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "state"
            self.assertEqual(read_snapshot(path, 100), (None, "state file missing"))
            path.write_text("")
            self.assertEqual(read_snapshot(path, 100), (None, "no overlay data"))
            path.write_text("s\toverlay.rows\t[]\n")
            self.assertEqual(read_snapshot(path, 100), (None, "no active snapshot"))
            path.write_text("s\toverlay.rows\t[")
            self.assertEqual(read_snapshot(path, 100), (None, "invalid or incomplete state"))
            path.write_text('s\toverlay.rows\t[{"hp":42}]\ns\toverlay.meta\t{"heartbeat":100}\n')
            self.assertEqual(read_snapshot(path, 99), (None, "future heartbeat"))
            self.assertEqual(read_snapshot(path, 100), ({"hp": 42}, "fresh"))
            self.assertEqual(read_snapshot(path, 107.99), ({"hp": 42}, "fresh"))
            self.assertEqual(read_snapshot(path, 108), (None, "stale heartbeat"))
