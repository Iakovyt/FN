import hashlib, json, pathlib, re, unittest
ROOT=pathlib.Path(__file__).resolve().parents[1]
def read(name): return (ROOT/name).read_text(encoding="utf-8")
class Integration(unittest.TestCase):
 def test_bundled_components_have_current_versions(self):
  p=read("scripts/prepare-resources.ps1")
  self.assertIn('$zapretVersion = "2.0.0"',p)
  self.assertIn('$tgwsVersion = "v1.12.0"',p)
 def test_build_verifies_release_manifest_and_current_engine(self):
  p=read("scripts/prepare-resources.ps1")
  self.assertIn("D684DD566FF286A4C4FC5615E06455058859F01E98142E2853468A9509AC3D70",p)
  manifest=read("scripts/zapret-2.0.0.sha256")
  self.assertIn("  bin/winws2.exe",manifest)
  self.assertIn("  lua/zapret-lib.lua",manifest)
 def test_headless_proxy_has_versioned_bundled_upgrade(self):
  self.assertIn('pub const PROXY_VERSION: &str = "1.12.0";',read("src-tauri/src/tgws.rs"))
  self.assertIn("httpx[http2]==0.28.1",read("scripts/build-tgws-headless.ps1"))
  self.assertIn("1.12.0",read("src-tauri/resources/tgws/source/proxy/__init__.py"))
 def test_existing_users_get_checked_package(self):
  source=read("src-tauri/src/github.rs")
  self.assertIn("a.digest",source)
  self.assertIn("Sha256::digest",source)
  self.assertIn("zapret-discord-youtube-{tag}.zip",source)
 def test_no_v1_parameters_sent_to_v2_hydra(self):
  s=read("src-tauri/src/strategy/benchmark.rs")
  self.assertIn("current_bat_pool",s)
  self.assertIn("build_batch_args(&strategy.id",s)
if __name__=="__main__":unittest.main()
