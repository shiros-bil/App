# Region and country GDP / population, 2020

Every map region (world*.json, props `p` = population, `g` = GDP in millions of USD) and every nation
(nations.json `pop`, `gdp` = sums of its regions).

Sources
- National totals: World Bank, 2020 — GDP in current USD (NY.GDP.MKTP.CD) and population (SP.POP.TOTL),
  via github.com/datasets/gdp and github.com/datasets/population.
  Without a World Bank 2020 figure (Taiwan, North Korea, South Sudan, Eritrea, Yemen GDP, Kosovo is XKX,
  small territories, Northern Cyprus…): national statistics / IMF WEO / UN estimates, listed in `SUP` in build.py.
- Regional GDP split: Kummu et al. (2025), *Downscaled gridded global dataset for GDP per capita (PPP)
  1990–2022*, Scientific Data 12:567 (CC-BY-4.0), ADM2 totals on GADM 4.1 units (48,009 districts),
  read from the PMTiles of github.com/thatguy67/adm2-gdp-map. Each district's share of its country's GDP
  is applied to the country's 2020 nominal GDP.
- Regional population split: the regions' existing shares within their country, scaled to the 2020
  national total (the population implied by the gridded GDP — total / per capita — is not reliable).

Steps
1. `dec.py` — district centroids (adm2.json); `dec2.py` — district outlines from the z8 tiles.
2. `regions.py world.json reg.pkl` — game regions as polygons; `join.py` — centroid fallback assignment.
3. `build.py` — country groups (overseas departments with France, Åland with Finland, Hong Kong and Macau
   apart from China, disputed Kashmir zones with their administering country…), district -> regions by
   overlap (slivers dropped; a district mostly in one region goes there whole; a split district by area x
   population density; only regions of the district's own country), population scaling.
4. `write.py` — writes the figures into the map files and nations.json.

Nations that hold part of another country (DNR/LNR, Somaliland, SDF, RSF, M23…) get the figures of the
regions they hold, so their parent country's total is lower than the World Bank figure by that much.
