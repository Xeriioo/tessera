import { useNavigate } from "@tanstack/react-router";
import { Tabs, TabsList, TabsTrigger } from "@tessera/ui/components/tabs";

import { useMyShares } from "@/hooks/use-shares";
import * as m from "@/paraglide/messages";

/** All of the account's shares, or its spaces. Nothing for an account that has none. */
export function SharesFilter({ only }: { only?: "spaces" }) {
  const navigate = useNavigate();
  const spaces = useMyShares("spaces", 0);
  if (!(only || spaces.data?.meta.total)) {
    return null;
  }
  return (
    <Tabs
      onValueChange={(value) =>
        navigate({
          search: { only: value === "spaces" ? "spaces" : undefined, page: 1 },
          to: "/shares",
        })
      }
      value={only ?? "all"}
    >
      <TabsList>
        <TabsTrigger value="all">{m.shares_filter_all()}</TabsTrigger>
        <TabsTrigger value="spaces">{m.shares_filter_spaces()}</TabsTrigger>
      </TabsList>
    </Tabs>
  );
}
