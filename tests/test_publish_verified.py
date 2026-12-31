import sys
import json
import tempfile
from copy import deepcopy
from unittest.mock import patch
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import publish_verified as publisher
from publish_verified import REPO, STABLE_JOBS, check_run


class AcceptedPublishTests(unittest.TestCase):
    def test_exact_source_and_all_three_platforms_required(self):
        source = "a" * 40
        run = {"id": 123, "head_sha": source, "status": "completed",
               "event": "workflow_dispatch", "path": ".github/workflows/release.yml",
               "head_repository": {"full_name": REPO}}
        jobs = [{"name": name, "conclusion": "success"} for name in STABLE_JOBS]
        check_run(run, jobs, "123", source, STABLE_JOBS)
        for platform in ("windows", "linux", "flatpak", "arch-smoke", "quality"):
            missing = [job for job in jobs if job["name"] != platform]
            failed = [dict(job, conclusion="failure") if job["name"] == platform else job for job in jobs]
            for bad in (missing, failed):
                with self.assertRaises(ValueError):
                    check_run(run, bad, "123", source, STABLE_JOBS)
        with self.assertRaises(ValueError):
            check_run(run, jobs, "123", "b" * 40, STABLE_JOBS)
        with self.assertRaises(ValueError):
            check_run(run, jobs + [{"name": "extra", "conclusion": "failure"}],
                      "123", source, STABLE_JOBS)
        with self.assertRaises(ValueError):
            check_run(dict(run, status="in_progress"), jobs, "123", source, STABLE_JOBS)


    def test_public_build_info_excludes_free_form_acceptance_and_checksums_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            output=Path(tmp)
            (output/'BUILD_INFO.json').write_text(json.dumps({'assets':[], 'acceptance':{'evidence':'PRIVATE SENSITIVE NOTE'}}),encoding='utf-8')
            (output/'SHA256SUMS').write_text('',encoding='ascii')
            jobs=[{'name':name,'conclusion':'success','runner_name':'private machine'} for name in STABLE_JOBS]
            path=publisher.public_build_info(output,'a'*40,'123','b'*64,'c'*64,jobs)
            report=json.loads(path.read_text(encoding='utf-8'))
            self.assertEqual(report['jobs'],{name:'success' for name in STABLE_JOBS})
            self.assertNotIn('PRIVATE',path.read_text(encoding='utf-8'))
            self.assertNotIn('private machine',path.read_text(encoding='utf-8'))
            self.assertIn(publisher.receipt(path,'a'*40)['sha256']+'  BUILD_INFO.json',(output/'SHA256SUMS').read_text(encoding='ascii'))


class FakeGitHub:
    def __init__(self, source):
        self.source = source
        self.ref = None
        self.current = None
        self.assets = []
        self.commands = []
        self.fail_upload = False

    def optional_api(self, path):
        if '/git/ref/tags/' in path:
            return deepcopy(self.ref)
        if '/releases/tags/' in path:
            return deepcopy(self.current) if self.current and not self.current['draft'] else None
        raise AssertionError(path)

    def gh(self, *args, json_result=False):
        self.commands.append(args)
        if args[:2] == ('api', '--method'):
            assert args[2] == 'POST'
            assert self.ref is None
            self.ref = {'object': {'type': 'commit', 'sha': args[-1].removeprefix('sha=')}}
        elif args[:3] == ('api', '--paginate', '--slurp'):
            if '/assets?' in args[-1]:
                return [deepcopy(self.assets)]
            return [[deepcopy(self.current)] if self.current else []]
        elif args[:2] == ('release', 'create'):
            assert '--draft' in args and '--verify-tag' in args and self.ref
            self.current = dict(id=19, tag_name=args[2], draft=True, prerelease='--prerelease' in args,
                                name=args[args.index('--title')+1], body=Path(args[args.index('--notes-file')+1]).read_text(encoding='utf-8'))
        elif args[:2] == ('release', 'upload'):
            assert self.current['draft'] and '--clobber' not in args
            for path in map(Path, args[5:]):
                self.assets.append(dict(name=path.name, digest='sha256:'+publisher.receipt(path,self.source)['sha256'],
                                        state='uploaded', size=path.stat().st_size))
                if self.fail_upload:
                    raise RuntimeError('interrupted upload')
        elif args[:2] == ('release', 'edit'):
            assert self.current['draft'] and '--draft=false' in args
            self.current['draft'] = False
        elif args == ('api', f'repos/{REPO}/releases/latest'):
            return deepcopy(self.current)
        else:
            raise AssertionError(args)
        return ''


class DraftReleaseTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        self.source = 'a' * 40
        self.notes = root / 'notes.md'
        self.notes.write_text('Release notes\n', encoding='utf-8')
        self.files = [root / name for name in ('windows.exe','linux.AppImage','linux.flatpak')]
        for path in self.files:
            path.write_bytes(path.name.encode())
        self.api = FakeGitHub(self.source)
        for key in ('gh','optional_api'):
            patcher = patch.object(publisher,key,getattr(self.api,key))
            patcher.start()
            self.addCleanup(patcher.stop)

    def publish(self):
        publisher.release('v9.9.9',self.source,'Pirate Cinema 9.9.9',self.notes,self.files)

    def edits(self):
        return [c for c in self.api.commands if c[:2] == ('release','edit')]

    def test_create_draft_upload_verify_publish_and_idempotent_repeat(self):
        self.publish()
        self.assertFalse(self.api.current['draft'])
        self.assertEqual(len(self.api.assets),3)
        self.assertEqual(len(self.edits()),1)
        first_edit=self.api.commands.index(self.edits()[0])
        self.assertTrue(any('/assets?' in c[-1] for c in self.api.commands[:first_edit]))
        self.publish()
        self.assertEqual(len(self.edits()),1)
        self.assertEqual(len(self.api.assets),3)

    def test_interrupted_upload_resumes_only_missing_files(self):
        self.api.fail_upload=True
        with self.assertRaises(RuntimeError): self.publish()
        self.assertTrue(self.api.current['draft'])
        self.assertEqual(len(self.api.assets),1)
        self.assertFalse(self.edits())
        self.api.fail_upload=False
        self.publish()
        self.assertFalse(self.api.current['draft'])
        self.assertEqual(len(self.api.assets),3)
        uploads=[c for c in self.api.commands if c[:2]==('release','upload')]
        self.assertEqual(len(uploads[-1][5:]),2)

    def test_conflicting_asset_never_publishes_or_overwrites(self):
        self.api.fail_upload=True
        with self.assertRaises(RuntimeError): self.publish()
        self.api.fail_upload=False
        self.api.assets[0]['digest']='sha256:'+'f'*64
        with self.assertRaisesRegex(ValueError,'Remote asset differs'): self.publish()
        self.assertTrue(self.api.current['draft'])
        self.assertFalse(self.edits())
        self.assertEqual(len([c for c in self.api.commands if c[:2]==('release','upload')]),1)

    def test_wrong_tag_never_moves_or_publishes(self):
        self.api.ref={'object':{'type':'commit','sha':'b'*40}}
        with self.assertRaisesRegex(ValueError,'does not match'): self.publish()
        self.assertFalse(any(c[:2]==('api','--method') for c in self.api.commands))
        self.assertIsNone(self.api.current)

    def test_wrong_draft_notes_never_publish(self):
        self.api.fail_upload=True
        with self.assertRaises(RuntimeError): self.publish()
        self.api.fail_upload=False
        self.api.current['body']='Different notes'
        with self.assertRaisesRegex(ValueError,'metadata differs'): self.publish()
        self.assertFalse(self.edits())

    def test_existing_partial_public_release_refuses_mutation(self):
        self.api.fail_upload=True
        with self.assertRaises(RuntimeError): self.publish()
        self.api.current['draft']=False
        self.api.fail_upload=False
        with self.assertRaisesRegex(ValueError,'missing accepted assets'): self.publish()
        self.assertFalse(self.edits())



if __name__ == "__main__":
    unittest.main()
