import { expect, test } from "nsh/test";
import { createCoversApi, type CoversClient, type GameMatch, type Grid } from "./covers-api";

test("the covers API forwards each command to the matching native method", async () => {
  const calls: string[] = [];
  const matches: GameMatch[] = [{ id: 7, name: "Hades", release_date: 1600214400 }];
  const grids: Grid[] = [
    {
      id: 9,
      url: "https://cdn2.steamgriddb.com/grid/9.png",
      thumb: "https://cdn2.steamgriddb.com/thumb/9.png",
      width: 600,
      height: 900,
      score: 5,
    },
  ];
  const client = {
    coverConfigured: () => {
      calls.push("coverConfigured");
      return true;
    },
    configureCoverKey: (key: string | null | undefined) => {
      calls.push("configureCoverKey:" + String(key));
    },
    openCoverKeyPage: () => {
      calls.push("openCoverKeyPage");
    },
    searchCoverGames: async (title: string) => {
      calls.push("searchCoverGames:" + title);
      return matches;
    },
    coverGrids: async (gameId: number) => {
      calls.push("coverGrids:" + gameId);
      return grids;
    },
    coverImage: (id: number) => {
      calls.push("coverImage:" + id);
      return id === 1 ? "data:image/png;base64,AAA" : null;
    },
  } as unknown as CoversClient;
  const api = createCoversApi(() => client);

  expect(await api.coverConfigured()).toBe(true);
  await api.configureCoverKey("key-1");
  await api.configureCoverKey(null);
  await api.openCoverKeyPage();
  expect(await api.searchCoverGames("Hades")).toEqual(matches);
  expect(await api.coverGrids(7)).toEqual(grids);
  expect(await api.coverImage(1)).toBe("data:image/png;base64,AAA");
  expect(await api.coverImage(2)).toBeNull();

  expect(calls).toEqual([
    "coverConfigured",
    "configureCoverKey:key-1",
    "configureCoverKey:null",
    "openCoverKeyPage",
    "searchCoverGames:Hades",
    "coverGrids:7",
    "coverImage:1",
    "coverImage:2",
  ]);
});
