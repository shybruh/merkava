// Instance pictures. Game instances keep theirs as merkava-icon.png in their folder; servers use
// server-icon.png, which Minecraft also shows next to the server in the multiplayer list (64×64).
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Instance } from "@/types";

/** Servers' icons must be exactly 64×64 or Minecraft ignores them */
export const iconSize = (instance: Instance) => (instance.kind === "server" ? 64 : 128);

/** Square PNG of `size`, cropped to the middle of the picture. Pixel art stays sharp. */
export function resizeImage(src: string, size: number): Promise<string> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      const side = Math.min(img.naturalWidth, img.naturalHeight);
      if (!side) return reject(new Error("That picture is empty"));
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = size;
      const ctx = canvas.getContext("2d")!;
      // Small pictures (like a pack.png) are pixel art: blow them up without blurring
      ctx.imageSmoothingEnabled = side > size;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, size, size);
      resolve(canvas.toDataURL("image/png"));
    };
    img.onerror = () => reject(new Error("That file isn't a picture Merkava can read"));
    img.src = src;
  });
}

/** Asks for a picture file; resolves with it as a data URL, or null when cancelled */
export function pickImage(): Promise<string | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "image/png,image/jpeg,image/webp,image/gif,image/bmp";
    input.onchange = () => {
      const file = input.files?.[0];
      if (!file) return resolve(null);
      const reader = new FileReader();
      reader.onload = () => resolve(typeof reader.result === "string" ? reader.result : null);
      reader.onerror = () => resolve(null);
      reader.readAsDataURL(file);
    };
    input.addEventListener("cancel", () => resolve(null));
    input.click();
  });
}

/** Sets (or with null, removes) the instance's picture. Returns the updated instance.
 *  `sourceUrl`: where the picture is on the web, so Discord can show it too. */
export async function setInstanceIcon(instance: Instance, image: string | null, sourceUrl?: string): Promise<Instance> {
  const png = image && (await resizeImage(image, iconSize(instance)));
  if (!isTauri()) return { ...instance, icon: png };
  return invoke<Instance>("instance_set_icon", { id: instance.id, png, sourceUrl: sourceUrl ?? null });
}

/** Uses a picture from the web (a modpack's icon) as the instance's picture */
export async function setIconFromUrl(instance: Instance, url: string): Promise<Instance> {
  // The backend downloads it: the webview can't read pixels from other sites
  if (!isTauri()) return { ...instance, icon: url };
  return setInstanceIcon(instance, await invoke<string>("image_data_url", { url }), url);
}
