import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/600.css";
import "@fontsource/jetbrains-mono/700.css";
import "@fontsource/jetbrains-mono/800.css";
import "./style.css";
import { on } from "./api";
import { startPinned } from "./pinned";
import { startStrip } from "./strip";
import { startTerminal } from "./terminal";

const root = document.getElementById("app")!;
if (location.hash === "#pinned") startPinned(root);
else if (location.hash === "#strip") startStrip(root);
else startTerminal(root);
// Everything may have changed: a backup was put back.
on("reload", () => location.reload());
