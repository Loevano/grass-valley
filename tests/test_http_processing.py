"""R20-1i.b.2 frozen processors; native API evidence, no playable hydration."""
import copy
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

import test_http_playback as playback
import test_http_populated as populated
import test_http_snapshots as terrain

RUST_SOURCES = playback.RUST_SOURCES + (
    'rust/crates/lantern-host/src/processing.rs',
    'rust/crates/lantern-host/src/processing/observation.rs',
    'rust/crates/lantern-host/src/processing/configuration.rs',
    'rust/crates/lantern-host/src/legacy/http_snapshot/metadata/production.rs',
    'rust/crates/lantern-host/examples/http_fixture/processing.rs',)


def processing_fixture(chunked=True):
    config = playback.playback_fixture(chunked)
    playback.static_case(config)
    entry = config['worlds'][0]
    entry['native_processing'] = {'enabled': True}
    for key in ('world', 'native_source'):
        town = entry[key]['towns']['first']
        worker = town['villagers'][2]
        shop = town['buildings'][worker['building_index']]
        shop['input_buffer'] = {'wood': 4.75}
        worker['sandbox'] = True
        worker['production_work'] = dict(task=['woodworking', 'sawpit', shop['x'], shop['y'], 'planks'], elapsed=.375)
        animation = worker['work_animation']
        animation['elapsed'] = 0
        for sample in animation['playback']:
            sample['elapsed'] = 0
    return config


def pair(config):
    for key in ('world', 'native_source'):
        town = config['worlds'][0][key]['towns']['first']
        worker = town['villagers'][2]
        yield town, worker, town['buildings'][worker['building_index']]


class ProcessingProtocol:
    call = terrain.TerrainProtocol.call
    chunked = True

    @classmethod
    def configuration(cls):
        return processing_fixture(cls.chunked)

    def test_complete_frozen_snapshot_and_repeated_reads(self):
        for _ in range(3):
            status, value = self.call('/api/world')
            self.assertEqual(status, 200)
            value.pop('players_sampled_at')
            self.assertEqual(value, terrain.reference(self.config, {}))
            self.assertNotIn('SYNTHETIC_SECRET', json.dumps(value))


class PythonProcessing(ProcessingProtocol, unittest.TestCase):
    setUpClass = classmethod(terrain.PythonTerrain.setUpClass.__func__)
    stop = classmethod(terrain.PythonTerrain.stop.__func__)


class PythonProcessingOrdinary(PythonProcessing):
    chunked = False


class RustProcessing(ProcessingProtocol, unittest.TestCase):
    setUpClass = classmethod(terrain.RustTerrain.setUpClass.__func__)
    stop = classmethod(terrain.RustTerrain.stop.__func__)
    make_native = classmethod(terrain.RustTerrain.make_native.__func__)
    read_copy = populated.RustReadHarness.read_copy

    def assert_snapshot(self, config):
        value = self.read_copy(config, '/api/world')
        value.pop('players_sampled_at')
        self.assertEqual(value, terrain.reference(config, {}))

    def test_outbound_wait_unload_interruption_suspension_grain_and_defaults_reload(self):
        for case in ('outbound', 'waiting', 'depositing', 'interrupted', 'suspended',
                     'grain', 'zero-progress', 'empty-defaults', 'explicit-default', 'null-default'):
            with self.subTest(case=case):
                config = copy.deepcopy(self.config)
                if case in ('outbound', 'waiting', 'depositing'):
                    playback.static_case(config, 'walking' if case == 'outbound' else
                                         'depositing' if case == 'depositing' else 'working',
                                         'unreachable' if case == 'waiting' else None)
                for town, worker, shop in pair(config):
                    a = worker['work_animation']
                    if case in ('outbound', 'waiting', 'depositing'):
                        a['elapsed'] = .125 if case == 'depositing' else 0
                        for sample in a['playback']: sample['elapsed'] = a['elapsed']
                    if case == 'waiting':
                        a.update(phase='waiting', resume_phase='working')
                        for sample in a['playback']: sample['phase'] = 'waiting'
                    if case == 'depositing':
                        worker.pop('production_work')
                        worker['pending_output'] = {'planks': .375}
                        worker['pending_workplace'] = {k: shop[k] for k in ('kind', 'x', 'y')}
                        shop['pending_output'] = {'planks': .375}
                    elif case == 'interrupted':
                        worker.pop('production_work')
                        worker.pop('work_animation')
                        worker.update(job='idle', building_index=None, x=a['x'], y=a['y'], facing=a['facing'])
                    elif case == 'suspended':
                        shop['construction'] = {'progress': 1.125, 'total': 30, 'upgrade': {'level': 2}}
                        target = {k: shop[k] for k in ('kind', 'x', 'y', 'footprint')}
                        worker.update(construction_target=target,
                            construction_position={'x': shop['x'] - 1, 'y': shop['y']},
                            construction_arrived=True,
                            construction_walk=dict(target=copy.deepcopy(target), job='woodworking',
                                path=[[shop['x'] - 1, shop['y']]], step=0))
                    elif case == 'grain':
                        mill = dict(kind='mill', x=shop['x'] + 4, y=shop['y'], footprint=[1, 1],
                            grain_work_queue=[dict(task=['milling', 'mill', shop['x'] + 4, shop['y'], 'flour'], elapsed=.625)])
                        town['buildings'].append(mill)
                    elif case == 'zero-progress': worker['production_work']['elapsed'] = 0
                    elif case == 'empty-defaults': shop['grain_work_queue'] = []
                    elif case == 'explicit-default': shop['recipe'] = 'planks'
                    elif case == 'null-default': shop['recipe'] = None
                self.assert_snapshot(config)

    def test_base_and_advanced_processor_families(self):
        # Native fixture advances a fractional productive clock using each real
        # recipe/worker/input owner; no public progress dictionary becomes evidence.
        import progression
        for kind in ('mill', 'bakery', 'butcher', 'smokehouse', 'fish_pond', 'tannery',
                     'smelter', 'saddler', 'steelworks', 'tradehouse'):
            with self.subTest(kind=kind):
                config = copy.deepcopy(self.config)
                spec = progression.PROFESSION_RECIPES.get(kind)
                selected = spec[-1] if spec else None
                inputs, output, _ = ((selected['inputs'], selected['output'], selected['amount'])
                                     if selected else progression.RECIPES[kind])
                job = progression.BUILDINGS[kind]['job']
                for town, worker, shop in pair(config):
                    shop.update(kind=kind, input_buffer={k: n * 4 for k, n in inputs.items()})
                    if selected: shop['recipe'] = output
                    worker.update(job=job, sandbox=True)
                    worker['production_work']['task'] = [job, kind, shop['x'], shop['y'], output]
                    worker['work_animation']['task'] = [job, kind, shop['x'], shop['y'], kind, shop['x'], shop['y']]
                self.assert_snapshot(config)

    def test_missing_stale_private_and_unsupported_production_refuse(self):
        for case in ('missing-config', 'missing-job', 'stale-job', 'missing-progress', 'stale-progress',
                     'wrong-output', 'wrong-workplace', 'private-progress', 'private-task',
                     'wrong-input', 'missing-input', 'private-input', 'unknown-recipe',
                     'stale-recipe', 'nondefault-omitted', 'private-grain', 'stale-grain',
                     'missing-grain', 'extra-grain', 'craft-queue', 'missing-frame'):
            with self.subTest(case=case):
                config = copy.deepcopy(self.config)
                entry = config['worlds'][0]
                town = entry['world']['towns']['first']
                worker = town['villagers'][2]
                shop = town['buildings'][worker['building_index']]
                progress = worker['production_work']
                if case == 'missing-config': entry['native_processing']['missing_config'] = True
                elif case == 'missing-job': entry['native_processing']['missing_job'] = True
                elif case == 'stale-job': entry['native_processing']['stale_job'] = True
                elif case == 'missing-progress': worker.pop('production_work')
                elif case == 'stale-progress': progress['elapsed'] += .125
                elif case == 'wrong-output': progress['task'][-1] = 'flour'
                elif case == 'wrong-workplace': progress['task'][2] += 1
                elif case == 'private-progress': progress['credentials'] = 'SYNTHETIC_PRIVATE_CANARY'
                elif case == 'private-task': progress['task'].append('SYNTHETIC_PRIVATE_CANARY')
                elif case == 'wrong-input': shop['input_buffer']['wood'] += .125
                elif case == 'missing-input': shop.pop('input_buffer')
                elif case == 'private-input': shop['input_buffer']['credentials'] = 1
                elif case == 'unknown-recipe': shop['recipe'] = 'SYNTHETIC_PRIVATE_CANARY'
                elif case in ('stale-recipe', 'nondefault-omitted'):
                    for t, w, s in pair(config):
                        s.update(kind='bakery', input_buffer={'wood': 4, 'flour': 8, 'milk': 4}, recipe='bread_rolls')
                        w.update(job='baking', sandbox=True)
                        w['production_work']['task'] = ['baking', 'bakery', s['x'], s['y'], 'bread_rolls']
                        w['work_animation']['task'] = ['baking', 'bakery', s['x'], s['y'], 'bakery', s['x'], s['y']]
                    if case == 'stale-recipe': shop['recipe'] = 'bread'
                    else: shop.pop('recipe')
                elif case in ('private-grain', 'stale-grain', 'missing-grain', 'extra-grain'):
                    for t, w, s in pair(config):
                        t['buildings'].append(dict(kind='mill', x=s['x'] + 4, y=s['y'], footprint=[1, 1],
                            grain_work_queue=[dict(task=['milling', 'mill', s['x'] + 4, s['y'], 'flour'], elapsed=.625)]))
                    grain = town['buildings'][-1]['grain_work_queue']
                    if case == 'private-grain': grain[0]['credentials'] = 'SYNTHETIC_PRIVATE_CANARY'
                    elif case == 'stale-grain': grain[0]['elapsed'] += .125
                    elif case == 'missing-grain': town['buildings'][-1].pop('grain_work_queue')
                    else: grain.append(copy.deepcopy(grain[0]))
                elif case == 'craft-queue': shop['craft_queue'] = []
                elif case == 'missing-frame': worker.pop('work_animation')
                with tempfile.TemporaryDirectory(dir=self.directory.name) as directory:
                    native = Path(directory) / 'native'
                    self.make_native(native, config)
                    before = {p.relative_to(native): p.read_bytes() for p in native.rglob('*') if p.is_file()}
                    result = subprocess.run([str(self.binary), 'http-read-copy', '--experimental',
                        '--source', str(native), '--bind', '127.0.0.1:0'], capture_output=True, timeout=10)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertNotIn(b'listening', result.stdout)
                    self.assertIn(b'coverage', result.stderr)
                    self.assertNotIn(b'SYNTHETIC_PRIVATE_CANARY', result.stdout + result.stderr)
                    self.assertEqual(before, {p.relative_to(native): p.read_bytes() for p in native.rglob('*') if p.is_file()})


class RustProcessingOrdinary(RustProcessing):
    chunked = False


if __name__ == '__main__':
    unittest.main()
