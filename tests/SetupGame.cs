// A hidden test window and a sample of the public RSMM state-file format.
// No game assets, Steam, real loader or user save data are involved.
using System;
using System.IO;
using System.Windows.Forms;

class SetupGame {
    [STAThread]
    static int Main() {
        string game = AppDomain.CurrentDomain.BaseDirectory;
        if (!File.Exists(Path.Combine(game, "test-only"))) return 1;
        string state = Path.Combine(game, "mods", "RavenswatchOverlay", ".rsmm_state");
        using (var window = new Form { Text = "Ravenswatch", ShowInTaskbar = false })
        using (var timer = new Timer { Interval = 250 }) {
            var handle = window.Handle;
            int ticks = 0;
            timer.Tick += delegate {
                long time = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
                File.WriteAllText(state,
                    "s\toverlay.rows\t[{\"hero_name\":\"Merlin\",\"level\":1,\"chapter\":0}]\n" +
                    "s\toverlay.meta\t{\"heartbeat\":" + time + "}\n" +
                    "n\toverlay.updated\t" + time + "\n");
                if (++ticks >= 24) Application.ExitThread();
            };
            timer.Start();
            Application.Run();
        }
        return 0;
    }
}
