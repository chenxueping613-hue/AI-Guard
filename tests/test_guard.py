import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import access
import metrics
import vault


class GuardTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.root = self.base / 'project'
        self.root.mkdir()

    def test_directory_boundaries(self):
        rules = dict(allowed=[self.root], sensitive=[self.root / 'private'])
        self.assertEqual(access.classify(self.root / 'private' / 'x', rules), '敏感目录')
        self.assertEqual(access.classify(self.root / 'private2', rules), '范围内')
        self.assertEqual(access.classify(self.base / 'project2', rules), '范围外')

    def test_procmon_accounting(self):
        path = self.base / 'events.csv'
        path.write_text('Process Name,Operation,Result,Detail,Path\n'
                        'Codex.exe,TCP Send,SUCCESS,"Length: 1,024",x\n'
                        'Codex.exe,WriteFile,SUCCESS,Length: 123,D:/x\n'
                        'Codex.exe,TCP Receive,SUCCESS,Length: 67,x\n')
        stats = metrics.account(path)[0]['Codex']
        self.assertEqual([stats[k] for k in ('Send','Receive','WriteFile')], [1024,67,123])

    def test_restore_and_stale_preview(self):
        v = vault.Vault(self.base / 'vault')
        a, b, c = [self.root / name for name in ('a.txt','b.txt','c.txt')]
        a.write_text('alpha')
        b.write_text('beta')
        point = v.create(self.root)
        a.write_text('changed')
        b.unlink()
        c.write_text('new')
        items = [r for r in v.compare(point)[1] if r[3]]
        undo = v.restore(point,self.root,items,32)
        self.assertEqual([f.read_text() for f in (a,b,c)], ['alpha','beta','new'])
        back = [r for r in v.compare(undo)[1] if r[3]]
        a.write_text('later')
        with self.assertRaises(ValueError):
            v.restore(undo,self.root,back,32)
        self.assertEqual(a.read_text(),'later')

    def test_collector_protocol(self):
        result = subprocess.run([sys.executable,'shell_ui.py','--collect'],
                                input='[{}, [], 0]', text=True, capture_output=True,
                                check=True, timeout=60)
        self.assertEqual(len(json.loads(result.stdout)),4)
