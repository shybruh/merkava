import { Badge } from "@/components/ui/badge";
import { isBedrock } from "@/lib/bedrock";
import { loaderLabel } from "@/lib/format";
import type { Instance } from "@/types";

/** Minecraft version and mod loader (with its version when there's room), or which Bedrock it is */
export function VersionBadges({ instance, loaderVersion }: { instance: Instance; loaderVersion?: boolean }) {
  return (
    <>
      <Badge variant="secondary">{instance.mcVersion}</Badge>
      {!isBedrock(instance) ? (
        <Badge variant="outline">
          {loaderLabel[instance.loader]}
          {loaderVersion && instance.loaderVersion && ` ${instance.loaderVersion}`}
        </Badge>
      ) : (
        instance.preview && <Badge variant="outline">Preview</Badge>
      )}
    </>
  );
}

export const BedrockBadge = () => <Badge className="bg-green-500/15 text-green-300">Bedrock</Badge>;
