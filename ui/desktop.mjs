export async function desktopUpdate() {
  const { invoke } = window.__TAURI__.core;
  const offer = await invoke("check_update");
  if (!offer) return null;
  const [version, notes] = offer;
  return {
    version,
    notes: notes.split("\n").filter(Boolean),
    apply: () => invoke("install_update", { version }),
  };
}
