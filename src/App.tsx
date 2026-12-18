import { OverlayHud } from "./components/OverlayHud";
import { SettingsView } from "./components/SettingsView";

export default function App({ view }: { view: "settings" | "overlay" }) {
  return view === "overlay" ? <OverlayHud /> : <SettingsView />;
}
