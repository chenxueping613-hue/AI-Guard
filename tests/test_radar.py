from unittest import TestCase

from radar import Radar


class RadarTest(TestCase):
    def test_unavailable_and_idle(self):
        r = Radar()
        r.record(10, [], 3, None)
        self.assertIsNone(r.history[-1]["tcp"])
        self.assertIsNone(r.history[-1]["files"])
        r.observe_files([], dict(allowed=[], sensitive=[]), 0, 0, 11)
        r.record(12, [], 3, [])
        frame = r.history[-1]
        self.assertEqual((frame["tcp"], frame["files"]["count"]), (0, 0))
        self.assertFalse(frame["files"]["allowed"])
        r.record(47, [], 3, [])
        self.assertIsNone(r.history[-1]["files"])

    def test_examples_cover_multiple_processes(self):
        r = Radar()
        r.observe_files([], dict(allowed=[], sensitive=[]), 0, 2, 50)
        peers = [('App', pid, '127.0.0.1', port)
                 for pid, port in [(1, 80), (1, 81), (2, 82)]]
        r.record(51, [], 3, peers)
        frame = r.history[-1]
        self.assertEqual(frame['tcp'], 3)
        self.assertEqual([item[2] for item in frame['items']], [1, 2])
        self.assertIsNone(frame['files']['count'])
        self.assertIsNone(frame['files']['flagged'])

    def test_frame_attribution_and_bounds(self):
        r = Radar()
        files = [("Tool", "tool.exe", "3", "open", "D:/Project/" + name)
                 for name in ("a","b","c","private/x","../different/file")]
        r.observe_files(files, dict(allowed=["D:/Project"], sensitive=["D:/Project/private"]), 1, 1, 50)
        rows = [((3, 10), "Tool", 0, 6000000), ((5, 20), "Other", 0, 3000000)]
        r.record(52, rows, 3, [("Other", 5, "::1", 443)])
        f = r.history[-1]
        self.assertEqual(f["write"], 3)
        self.assertEqual(f["items"][0], ["write", "Tool", 3, 2])
        self.assertEqual(f["items"][-1], ["tcp", "Other", 5, "[::1]:443"])
        self.assertEqual(f["files"]["count"], 5)
        self.assertEqual(f["files"]["flagged"], 2)
        self.assertEqual([x[0] for x in f["files"]["items"]], ["敏感目录","范围外","范围内","范围内"])
        for i in range(61):
            r.record(53+i, [], 3, [])
        self.assertEqual(len(r.history),60)
        r.clear()
        self.assertFalse(r.history)
        self.assertIsNone(r.files)
