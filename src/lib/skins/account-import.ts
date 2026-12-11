// After a Microsoft sign-in, the skin that account wears goes into the skin library (once:
// a skin that's already there pixel for pixel isn't added again).
import { setAccountSkin } from "@/lib/account-face";
import { getWardrobe } from "@/lib/microsoft";
import { flattenPixels, loadDocs, newLayer, readSkinImage, saveDocs, type SkinDoc } from "@/lib/skins/document";

/** Fired after the library changed outside the Skins page, so an open page reloads it */
export const SKINS_CHANGED = "merkava:skins-changed";

const samePixels = (a: ImageData, b: ImageData) => a.data.length === b.data.length && a.data.every((v, i) => v === b.data[i]);

/** Adds the account's current skin to the library. Resolves to whether it was added; never throws. */
export async function importAccountSkin(uuid: string, username: string): Promise<boolean> {
  try {
    const wardrobe = await getWardrobe(uuid);
    if (!wardrobe.skin) return false;
    void setAccountSkin(uuid, wardrobe.skin);
    const { pixels, model } = await readSkinImage(wardrobe.skin);
    const docs = await loadDocs();
    if (docs.some((d) => samePixels(flattenPixels(d.layers), pixels))) return false;
    const doc: SkinDoc = {
      id: crypto.randomUUID(),
      name: username,
      model: wardrobe.slim ? "slim" : model,
      layers: [newLayer("Skin", pixels)],
      updated: new Date().toISOString(),
    };
    saveDocs([doc, ...docs]);
    window.dispatchEvent(new Event(SKINS_CHANGED));
    return true;
  } catch (e) {
    console.warn("Couldn't import the account's skin", e);
    return false;
  }
}
