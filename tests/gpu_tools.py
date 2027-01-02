"""Offline checks for the porting tools. Run with python3 -I -S -B tests/gpu_tools.py."""
import hashlib
import io
import json
import runpy
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[1]
report = runpy.run_path(str(ROOT / "tools/gpu/asase-report.py"))
checks = report["results"]
shaders = runpy.run_path(str(ROOT / "native/windows/shaders.py"))
layout = shaders["layout"]
resources = shaders["r"]


class CausticFootprints(unittest.TestCase):
    def test_metal_specialization_keeps_the_same_ray_weights_and_order(self):
        # A changed HLSL function boundary alone can change the archived DXIL.
        # Keep the two loop bodies equivalent without changing old observations.
        source = (ROOT / "assets/shaders/caustics.h").read_text()
        loops = source.split("for(int y=-extent;y<=extent;y++){")[1:]
        self.assertEqual(len(loops), 2)
        bodies = ["".join(loop.split("delta+=")[0].replace("#pragma unroll", "").split()) +
                  loop.split("delta+=")[1].split(";")[0] for loop in loops]
        self.assertEqual(*bodies)
        for extent in (1, 2, 3):
            self.assertIn(f"sumBeams<{extent}>", source)


class BankRegression(unittest.TestCase):
    def test_reviewed_mirror_change_does_not_mask_other_settings(self):
        bank = runpy.run_path(str(ROOT / "tools/gpu/bank-regression.py"))
        upgrade = bank["mirror_upgrade"]
        old = "diagnostics=SHORE_DXR BANK_MENISCUS\nwaterside_dxil=4104b6f033bd81dd\n"
        new = "diagnostics=SHORE_DXR BANK_MENISCUS BANK_SURFACE\nwaterside_dxil=e667e1bc7267bd37\n"
        self.assertTrue(upgrade(old, new))
        self.assertFalse(upgrade(old, new.replace("SHORE_DXR ", "")))
        self.assertFalse(upgrade(old, new.replace("e667", "abcd")))
        self.assertFalse(upgrade(old, new.replace(" BANK_SURFACE", "")))

    def test_bank_gallery_points_at_recorded_frames(self):
        import re
        bank = runpy.run_path(str(ROOT / "tools/gpu/bank-regression.py"))
        page = (ROOT / "tools/gpu/bank-regression.html").read_text()
        shots = re.findall(r"\['([a-z]+)',(\d+),", page)
        self.assertEqual(set(bank["SCENES"]), {name for name, tick in shots})
        self.assertEqual(set(bank["PRESETS"]), set(re.findall(r'<button value="([a-z]+)"', page)))
        for name, tick in shots:
            path = ROOT / bank["scene"](name)
            self.assertIn(tick + " mark", path.read_text().splitlines())


class VirtualFlume(unittest.TestCase):
    def test_swim_controls_survive_refinement(self):
        m = runpy.run_path(str(ROOT / "tools/gpu/flume/swim.py"))
        plan = m["PLAN"]
        self.assertEqual(len(m["MAIN"]), 12)
        for key in m["MAIN"]:
            controls = plan[key][2:-1]
            self.assertEqual(plan[key], [4, 30, *controls, 1])
            self.assertEqual(plan[key+"_fine"], [6, 30, *controls, 0])
            self.assertEqual(plan[key+"_dt"], [4, 45, *controls, 0])
        self.assertEqual(plan["wave"], plan["repeat"])
        self.assertEqual(plan["step"], plan["wave_dt"])

    def test_swim_force_and_free_motion(self):
        m = runpy.run_path(str(ROOT / "tools/gpu/flume/swim.py"))
        a = dict(x=35, y=12, yaw=0, u=-.09, v=.12, w=-.03)
        b = dict(x=34.985, y=12.02, yaw=-.005, u=-.12, v=.16, w=-.02,
                 thrust=39, side=0, moment=171)
        m["validate"]([a, b])
        for key in ("x", "u", "yaw", "thrust", "moment"):
            with self.assertRaises(ValueError):
                m["validate"]([a, dict(b, **{key: b[key]+.001})])

    def test_foil_interval_average(self):
        m = runpy.run_path(str(ROOT / "tools/gpu/flume/foil.py"))
        log = [{"ct": 99}] + [{"ct": i % 40} for i in range(640)]
        self.assertEqual(m["cycles"](log), [19.5]*16)
        for name, high in m["HIGH"].items():
            self.assertEqual(m["PLAN"][name][2:], m["PLAN"][high][2:])

    def test_foil_probe_coordinates(self):
        m = runpy.run_path(str(ROOT / "tools/gpu/flume/foil.py"))
        # Probe 3 chords downstream (x=5 in the crop), ignoring the
        # repeated final frame and the transverse velocity.
        v = [0]*(200*80*81*2)
        for t in range(80):
            v[(t*80+37)*400+198] = 4096
            v[(t*80+37)*400+201] = -4096
        p = m["section"](v)
        self.assertEqual(p[37], .5)
        self.assertEqual(sum(p), .5)

    def test_lift_frequency(self):
        import math
        estimate = runpy.run_path(str(ROOT / "tools/gpu/flume/report.py"))["frequency"]
        # Start between peaks and sample a period not divisible by dt.
        rows = [dict(t=i/10, cl=math.sin(math.tau*.302*i/10+.84)) for i in range(401)]
        self.assertAlmostEqual(estimate(rows), .302, places=5)
        for short in (rows[:50], [dict(t=i/10, cl=0) for i in range(401)]):
            with self.assertRaisesRegex(ValueError, "too few"):
                estimate(short)


class WindowsCollection(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name) / "windows-matched"
        self.folder.mkdir()
        self.job = "Asase7-example-matched"
        self.path = "D:/Igarape/experiments/" + self.job
        (self.folder / "job").write_text(self.path + "\n")
        self.partial = self.folder / "incoming.tar"
        self.final = self.folder / "measurements.tar"
        self.image = self.folder.parent / "win1-entry/0000.png"
        self.collect = runpy.run_path(str(ROOT / "tools/gpu/collect-windows.py"))["collect"]
        self.receive = Mock()
        self.info = Mock()
        self.usage = Mock()
        self.usage.return_value.free = 2 * 1024**3
        self.enterContext(patch.dict(self.collect.__globals__, remote_info=self.info, receive=self.receive,
                                     shutil=Mock(disk_usage=self.usage)))
        self.archive("win1-entry/0000.png")

    def archive(self, name):
        data = io.BytesIO()
        with tarfile.open(fileobj=data, mode="w") as tar:
            file = tarfile.TarInfo(name)
            file.size = 3
            tar.addfile(file, io.BytesIO(b"png"))
        self.data = data.getvalue()
        self.info.return_value = len(self.data), hashlib.sha256(self.data).hexdigest()

    def fetch(self):
        self.collect(self.folder, self.job, self.path)

    def test_resume_and_reuse(self):
        def transfer(remote, partial, resume):
            self.assertEqual(remote, "/" + self.path)
            self.assertFalse(self.final.exists() or self.image.exists())
            if not resume:
                partial.write_bytes(self.data[:100])
                raise ConnectionError
            with partial.open("ab") as f:
                f.write(self.data[100:])
        self.receive.side_effect = transfer
        with self.assertRaises(ConnectionError):
            self.fetch()
        self.fetch()
        self.assertEqual(self.image.read_bytes(), b"png")
        self.assertFalse(self.partial.exists())
        self.fetch()
        self.assertEqual(self.receive.call_count, 2)

    def test_legacy_and_wrong_name(self):
        marker = self.folder / "job"
        marker.write_text(self.job)
        self.usage.return_value.free = 0
        with self.assertRaisesRegex(ValueError, "Insufficient space"):
            self.fetch()
        self.info.assert_called_once_with(self.job)
        self.receive.assert_not_called()
        marker.write_text(self.path + "-different")
        with self.assertRaisesRegex(ValueError, "differs"):
            self.fetch()
        self.assertEqual(self.info.call_count, 1)

    def test_bad_digest_retains_files(self):
        for path in (self.partial, self.final):
            path.write_bytes(bytes(len(self.data)))
            with self.assertRaises(ValueError):
                self.fetch()
            self.assertFalse(self.image.exists())
            self.assertEqual(path.read_bytes(), bytes(len(self.data)))
        self.receive.assert_not_called()

    def test_unexpected_output(self):
        self.archive("windows-matched/job")
        self.partial.write_bytes(self.data)
        with self.assertRaisesRegex(ValueError, "Unexpected archive entry"):
            self.fetch()
        self.assertFalse(self.final.exists())


class BakeChecks(unittest.TestCase):
    def setUp(self):
        self.job = runpy.run_path(str(ROOT / "tools/gpu/verify-bake.py"))
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = Path(temp.name)
        gpu = ROOT / "tools/gpu"
        inputs = {"optix_job.py": gpu / "optix_job.py", "light.settings": gpu / "light.settings",
                  "study.py": gpu / "probes.py", "bank.py": gpu / "bank.py",
                  "asase_sprigs.png": ROOT / "assets/asase_sprigs.png"}
        for name in ("geometry.bin", "light.bank"):
            inputs[name] = self.directory / name
            inputs[name].write_bytes(b"fixture")
        self.report = dict(blender="5.2.6 LTS", engine="CYCLES", device="GPU", backend="OPTIX",
                           probes=29820, valid=178920, samples=48, bake_samples=1024,
                           bake_settings=dict(seed=507, adaptive=False, max_bounces=5, diffuse_bounces=3,
                                              transparent_max_bounces=20),
                           sha256={name: self.job["digest"](p) for name, p in inputs.items()})

    def verify(self):
        (self.directory / "report.json").write_text(json.dumps(self.report))
        self.job["verify"]("swimmers", self.directory)

    def test_preview_samples_must_not_leak_into_the_bake(self):
        self.verify()
        self.report["bake_samples"] = self.report["samples"]
        with self.assertRaisesRegex(ValueError, "bake_samples"):
            self.verify()
        self.report["bake_samples"] = 1024
        self.report["bake_settings"]["adaptive"] = True
        with self.assertRaisesRegex(ValueError, "bake_settings"):
            self.verify()

    def test_reject_unmatched_bake_and_missing_source(self):
        (self.directory / "light.bank").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "light.bank"):
            self.verify()
        del self.report["sha256"]["bank.py"]
        with self.assertRaisesRegex(ValueError, "Unexpected bake inputs"):
            self.verify()


class BindingLayout(unittest.TestCase):
    def setUp(self):
        self.registers = layout.inventory(resources.VIEWS)
        self.slots = list(resources.HEAP)

    def test_draw_ranges_and_heap(self):
        # Snapshot of the port's independently verified root signature.
        self.assertEqual(layout.ranges(resources.TABLES["street"], self.registers),
                         [["SRV", 0, 31, 0], ["SRV", 37, 4, 31], ["SRV", 42, 3, 35], ["SRV", 48, 2, 38]])
        self.assertEqual(layout.ranges(resources.TABLES["samples"], self.registers),
                         [["SRV", 35, 2, 0], ["UAV", 0, 2, 2]])
        self.assertEqual(len(self.slots), 134)
        self.assertEqual(self.slots[38:40], ["wideSun", "powerShadow"])
        self.assertEqual(self.slots[31:35], ["membraneMap", "printMap", "cloudField", "probes"])
        self.assertNotIn("marks", self.slots)
        self.assertNotIn("eye", self.slots)

    def test_duplicate_and_incompatible_views(self):
        for bad in [("pigment", "t99", "Texture2D", "duplicate name"),
                    ("another", "t37", "Texture3D", "duplicate register"),
                    ("another", "t99", "RWTexture2D<float>", "wrong access")]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                layout.inventory(resources.VIEWS + (bad,))

    def test_writes_alias_only_across_signatures(self):
        layout.validate(self.registers, self.slots, resources.TABLES, resources.ROOTS)
        # gridOut, sceneOut and historyBuffer intentionally reuse u0.
        self.registers["curvatureOut"] = self.registers["gridOut"]
        with self.assertRaisesRegex(ValueError, "Duplicate register u0 in wind"):
            layout.validate(self.registers, self.slots, resources.TABLES, resources.ROOTS)

    def test_missing_and_displaced_views(self):
        with self.assertRaisesRegex(ValueError, "Missing binding probes"):
            layout.validate({k: v for k, v in self.registers.items() if k != "probes"},
                            self.slots, resources.TABLES, resources.ROOTS)
        last = len(self.slots) - 1 - self.slots[::-1].index("detailSrc")
        self.slots[last], self.slots[last-1] = self.slots[last-1], self.slots[last]
        with self.assertRaisesRegex(ValueError, "Non-contiguous table tileInput"):
            layout.validate(self.registers, self.slots, resources.TABLES, resources.ROOTS)

    def test_repeated_views_cannot_go_missing(self):
        for name in ("src", "gridOut", "mirrorSource", "domeOut"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                incomplete = self.slots.copy()
                incomplete.remove(name)
                layout.validate(self.registers, incomplete, resources.TABLES, resources.ROOTS)

    def test_table_follows_a_register_move(self):
        self.registers["probes"] = "t50"
        bindings = layout.ranges(resources.TABLES["street"], self.registers)
        self.assertIn(["SRV", 50, 1, 34], bindings)
        self.assertEqual(bindings[-2:], [["SRV", 42, 3, 35], ["SRV", 48, 2, 38]])

    def test_ray_bindings_follow_pose_and_trace(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            shaders["generate"](out)
            self.registers.update(mesh="t110", faces="t111", hits="u6", CameraSize="b12")
            shaders["ray_sources"](out, ROOT / "native/windows", self.registers)
            header = layout.cpp(self.registers, self.slots)
            self.assertIn("constexpr UINT mesh = 110;", header)
            self.assertIn("reg::CameraSize, 0, 3", header)
            for file in ("pose_rays.inc", "primary.hlsl"):
                src = (out/file).read_text()
                for slot in ("t110", "t111", "u6", "b12"):
                    self.assertIn(f"register({slot})", src)
            self.assertNotIn("RaytracingAccelerationStructure", (out/"pose_rays.inc").read_text())
            self.assertIn("RayQuery<", (out/"primary.hlsl").read_text())

    def test_no_manual_shader_registers(self):
        for path in (ROOT / "native/windows").glob("*.hlsl"):
            self.assertNotRegex(path.read_text(), r"\bregister\s*\(", path.name)


class GpuTools(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_declarations(self):
        source = "\n".join((ROOT / "native" / name).read_text()
                           for name in ("gpu.h", "scene.h", "windows/packets.h"))
        registers = layout.inventory(resources.VIEWS)
        model, street = shaders["declarations"](source, registers)
        self.assertIn("float4 probes[AquaCrawlers][AquaProbes][AquaProbeNodes];", model)
        self.assertIn("AquaPose poses[AquaShorePoses];", model)
        self.assertIn("AquaWaves steps;", street)
        self.assertIn("AquaPlume plumes[AquaSiltCapacity];", street)
        with self.assertRaises(ValueError):
            shaders["declarations"](source.replace("AquaPose poses", "AquaPose *poses"), registers)

    def test_shader_slots(self):
        assemble = shaders["assemble"]
        for template, groups in [
            ("// @A\n", []),
            ("// @A\n// @A\n", [{"A": "x"}]),
            ("// @A\n", [{"A": "x"}, {"A": "y"}]),
            ("// @AB\n", [{"A": "x"}]),
        ]:
            with self.assertRaisesRegex(ValueError, "shader slot"):
                assemble(template, *groups)

    def test_windows_shader_generation(self):
        shaders["generate"](self.root)
        report = (self.root / "gpu_bindings.tsv").read_text().splitlines()
        self.assertEqual(len(report), 1 + len(resources.VIEWS))
        self.assertIn("membraneMap\tt37\tTexture2D\t31\tFin transmission", report)
        street = (self.root / "scenery.hlsl").read_text()
        self.assertNotIn("// @", street)
        # Hardware stages call the shared model. The generator must not
        # introduce a second copy derived from the Metal entry points.
        for name in ("cloudNoise", "plantResponse", "windPacket", "windWaves", "contactWaves"):
            self.assertIn(name + "(", street)
            self.assertNotRegex(street, r"(?m)^\w+ " + name + r"\(")

    def test_revisions(self):
        self.assertIsNone(report["revisions"](self.root, "matched"))
        for name in ("mac", "windows"):
            folder = self.root / (name + "-matched")
            folder.mkdir()
            (folder / "revision").write_text(name)
        with self.assertRaisesRegex(ValueError, "Mixed revisions"):
            report["revisions"](self.root, "matched")

    def test_replay_integrity(self):
        folder = self.root
        (folder / "device.txt").write_text("2304x1296 / MSAA 2 / mirror 4 / test")
        (folder / "input.scene").write_text("asase 0 0 1 1\n1 mark\n")
        log = folder / "frames.csv"
        log.write_text("tick,warmup,gpu_ms\n0,1,9\n1,0,2\n")
        self.assertEqual(checks["sequence"](folder)[2], ["0001.png"])
        for bad in ("1,1,2", "2,0,2", "1,0,nan", "1,0,inf", ""):
            log.write_text("tick,warmup,gpu_ms\n0,1,9\n" + bad)
            with self.assertRaisesRegex(ValueError, "Bad frame"):
                checks["sequence"](folder)

    def test_effects_and_backend_specific_diagnostics(self):
        a, b = self.root / "mac", self.root / "pc"
        compare = checks["compare_conditions"]
        self.assertEqual(compare(a, b, 1), "unrecorded")
        for folder, backend, diagnostics in ((a, "metal", ""), (b, "d3d12", "GPU_STAGES")):
            folder.mkdir()
            (folder / "device.txt").write_text("2304x1296 / MSAA 2 / mirror 4 / test")
            (folder / "render.txt").write_text(
                f"render=1\napp=asase\nstep=1/60\ninput=abcd\nbackend={backend}\nflags=\ndiagnostics={diagnostics}\n"
                "target=2304x1296 / MSAA 2 / mirror 4\nmaps=x\nprobes=y\nmicro=z\nculling=1\nroad_cache=1\n")
            header = "tick,paused,grain,spill,adaptation,focus_drift,dof,bounce,maps,probes,micro,probes_requested\n"
            (folder / "effects.csv").write_text(header + "0,0,1,1,1,1,1,1,1,1,1,1\n")
        self.assertEqual(compare(a, b, 1), "matched")
        (b / "effects.csv").write_text(header + "0,0,1,1,1,1,0,1,1,1,1,1\n")
        with self.assertRaisesRegex(ValueError, "tick 0 .*dof"):
            compare(a, b, 1)
        (b / "effects.csv").write_text(header)
        with self.assertRaisesRegex(ValueError, "Bad effects"):
            compare(a, b, 1)

    def test_gpu_timing_columns(self):
        path = self.root / "stages.csv"
        frames = [{"tick": "0", "gpu_ms": "3"}]
        path.write_text("passes,street,bake,film\nflow,begin,imports,\npasses,1,0,2\n")
        self.assertEqual(checks["timing_rows"](path, frames), [{"street": 1, "bake": 0, "film": 2}])
        for bad in ("passes,1,2", "passes,1,0,2,0", "passes,1,-1,3", "passes,1,0,nan",
                    "passes,1,0,1", "passes,1,0,2\npasses,1,0,2", ""):
            path.write_text("passes,street,bake,film\n" + bad)
            with self.assertRaises(ValueError):
                checks["timing_rows"](path, frames)
        path.write_text("passes,street,street,film\npasses,0,1,2\n")
        with self.assertRaisesRegex(ValueError, "duplicate"):
            checks["timing_rows"](path, frames)

    def test_semantic_animals_do_not_depend_on_transfer_rows(self):
        trace = checks["trace"]
        a, b = self.root / "left", self.root / "right"
        header = "tick,subject,state,x,y,z,forward_x,forward_y,forward_z,feeding\n"
        bodies = [f"0,{kind}-{i+1},present,1,2,3,0,1,0,\n"
                  for kind, count in (("swimmer", 3), ("crawler", 8)) for i in range(count)]
        prey = ["0,pikaia-1,absent,,,,,,,\n",
                "0,pikaia-2,swimming,0,0,0,1,0,0,\n",
                "0,pikaia-3,held,1,2,3,0,1,0,0\n"]
        for folder in (a, b):
            folder.mkdir()
            (folder / "animals.csv").write_text(header + "".join(bodies + prey))
        path = b / "animals.csv"
        path.write_text(header + "".join(reversed(bodies + prey)))
        compare = trace["compare_animals"]
        self.assertEqual(compare(a, b, 1)["prey_coverage"], "full")
        for before, after, reason in [
                ("held,1,2,3", "held,1,2,4", "pikaia-3 prey"),
                ("1,0,0,\n", "0,1,0,\n", "pikaia-2 prey_angle_deg"),
                ("held,1,2,3,0,1,0,0", "held,1,2,3,0,1,0,0.7", "feeding"),
                ("held,1,2,3,0,1,0,0", "swimming,1,2,3,0,1,0,", "state"),
                ("pikaia-3", "pikaia-1", "Unexpected animal"),
                ("absent,,,,,,,", "absent,0,,,,,,", "Unexpected state"),
                ("held,1", "held,nan", "Invalid observation"),
                (prey[2], "", "Missing or invalid animal"),
                ("0,pikaia-1", "1,pikaia-1", "Missing or invalid animal")]:
            with self.subTest(reason=reason):
                path.write_text((a / path.name).read_text().replace(before, after))
                with self.assertRaisesRegex(ValueError, reason):
                    compare(a, b, 1)

    def test_pikaia_direction_is_measured_as_an_angle(self):
        angle = checks["trace"]["angle"]
        self.assertEqual(angle((0, 1, 0), (0, 1, 0)), 0)
        self.assertAlmostEqual(angle((1, 0, 0), (-1, 0, 0)), 180)
        self.assertAlmostEqual(angle((1, 0, 0), (1, .0001, 0)), .00572958)

    def test_motion(self):
        a, b = self.root / "a", self.root / "b"
        for folder in (a, b):
            folder.mkdir()
            (folder / "selection.csv").write_text("tick,mode,subject\n0,orbit,\n")
            (folder / "camera.csv").write_text("tick,time,x,y,z,forward_x,forward_y,forward_z\n0,0,1,2,3,0,1,0\n")
            (folder / "contact.csv").write_text("tick,tap_time,steps,escaping,prints\n0,,0,0,0\n")
            (folder / "pose.csv").write_text("tick,id,x,y,z,attitude_x,attitude_y,attitude_z\n" +
                                             "".join(f"0,{i},1,2,3,0,1,0\n" for i in range(51)))
        delta = checks["compare"](a, b, 1)
        self.assertEqual(delta["prey"], 0)
        self.assertEqual(delta["prey_coverage"], "legacy-positions")
        self.assertIsNone(delta["feeding"])
        pose = b / "pose.csv"
        pose.write_text(pose.read_text().replace("0,50,1,", "0,50,1.001,"))
        with self.assertRaisesRegex(ValueError, "prey"):
            checks["compare"](a, b, 1)


if __name__ == "__main__":
    unittest.main()
