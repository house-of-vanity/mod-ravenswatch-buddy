// Minimal RSMM command double. Never write outside the disposable game and profile.
using System;
using System.IO;
using System.IO.Compression;

class SetupManager {
    static int Main(string[] args) {
        string game = Environment.GetEnvironmentVariable("RSMM_GAME_DIR");
        string profile = Environment.GetEnvironmentVariable("RSMM_MODS_DIR");
        if (!File.Exists(Path.Combine(game, "test-only"))) return 10;
        string mod = Path.Combine(profile, "RavenswatchOverlay");
        string runtime = Path.Combine(game, "mods", "RavenswatchOverlay");
        File.AppendAllText(Path.Combine(game, "commands"), args[0] + "\n");
        switch (args[0]) {
        case "doctor":
            string code = File.Exists(Path.Combine(game, "stale")) ? "patterns.stale" :
                          File.Exists(Path.Combine(game, "old-loader")) ? "loader.stale-plant" : "";
            Console.WriteLine("{\"ok\":true,\"sections\":[{\"results\":[{\"code\":\"" + code + "\"}]}]}");
            break;
        case "update-data":
            bool match = File.Exists(Path.Combine(game, "matching-update"));
            if (Array.IndexOf(args, "--check") < 0) {
                if (!match) return 14;
                File.Delete(Path.Combine(game, "stale"));
            }
            Console.WriteLine(match ? "{\"exe_match\":true}" : "{\"exe_match\":false}");
            break;
        case "json":
            if (args[1] != "install-local-mod" || Directory.Exists(mod)) return 11;
            ZipFile.ExtractToDirectory(args[2], profile);
            Console.WriteLine("{\"ok\":true,\"slug\":\"RavenswatchOverlay\"}");
            break;
        case "apply":
            if (File.Exists(Path.Combine(game, "fail"))) return 12;
            if (File.Exists(Path.Combine(mod, "manifest.toml"))) {
                Directory.CreateDirectory(runtime);
                foreach (string file in Directory.GetFiles(mod))
                    if (Path.GetFileName(file) != "config.toml")
                        File.Copy(file, Path.Combine(runtime, Path.GetFileName(file)), true);
            }
            break;
        case "install-loader":
            File.Delete(Path.Combine(game, "old-loader"));
            Directory.CreateDirectory(Path.Combine(game, "rsmm", "lib"));
            File.WriteAllText(Path.Combine(game, "winhttp.dll"), "test");
            File.WriteAllText(Path.Combine(game, "rsmm", "lib", "rsmm.lua"), "test");
            File.WriteAllText(Path.Combine(game, "asset_map.json"), "{}");
            File.WriteAllText(Path.Combine(game, "rsmm_loader_flags.json"),
                              "[\"RSMM_ENABLE_HERO_CAPTURE\"]");
            break;
        default:
            return 13;
        }
        return 0;
    }
}
