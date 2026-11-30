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
  is applied to the country's 2020 nominal GDP. The district totals are brought to 2020 with the dataset's
  own yearly GDP per capita (Zenodo 10.5281/zenodo.16741980, tabulated_adm2/adm1/adm0_gdp_perCapita.csv):
  total 2022 x per capita 2020 / 2022 — by the district's own series for 55 % of the world GDP, its ADM1
  series for 27 %, the national series for 18 % (`f2020.py`). 89.4 % of the world GDP in that dataset rests on compiled
  official subnational statistics (DOSE v2, OECD TL2/TL3, Eurostat NUTS2, national offices), 10.6 % is
  modelled (countries that publish no regional accounts).
- Official 2020 regional GDP replaces the split where it could be obtained here: India — RBI Handbook of
  Statistics on Indian States (2025 edition), GSDP at current prices, FY 2020-21 (33 states and UTs), via
  github.com/itihas-data/itihas (`gdp_official.py`); China (NBS), USA (BEA), Russia (Rosstat GRP), Germany
  (VGR der Länder), Brazil (IBGE), Canada (StatCan), South Korea (KOSTAT), Mexico (INEGI), Indonesia (BPS) — 2020, Australia (ABS) — 2019-20, Japan (Cabinet Office) — FY2019: official figures
  entered from memory (not verifiable here; only the shares inside each country matter).
- Regional population, 2020:
  1. Meta Data for Good High Resolution Settlement Layer, population by GADM ADM2 unit
     (s3://dataforgood-fb-data/gadm_hrsl_pop/gadm_pop_2022-02-05.tsv, census-calibrated, ~2020) — 146 countries;
  2. official 2020 statistics (official.py): Russia (Rosstat, 1 Jan 2020), China (census 2020), Ukraine
     (State Statistics, 1 Jan 2020; DNR/LNR-held districts their own estimates), Canada (StatCan, 1 Jul 2020),
     Australia (ABS, Jun 2020), Mexico (INEGI census 2020), Israel (CBS, end 2020), Palestine (PCBS, mid-2020), plus single big-city
     regions where the HRSL district sums are off (Bangkok, Kinshasa, Tashkent, Mexico City, Seoul, …);
  3. countries with neither (Iran, Myanmar, Afghanistan, Sudan, Morocco, Saudi Arabia, Venezuela, North
     Korea, Syria, Cuba, …; 6.8 % of the world population): the regions' shares from the latest census,
     which is how 2020 regional estimates are made where no 2020 count exists;
  plus, before HRSL, Wikidata population with point in time 2020 (else 2019 / 2021) — figures from the
  national statistics offices — for 1,657 regions (regions matched to Wikidata through the Natural Earth
  admin-1 `wikidataid`, one item per region: `ne_match.py`, `wd.py`, `wd_apply.py`);
  every country is then scaled to its World Bank 2020 total. (The population implied by the gridded GDP —
  total / per capita — is not reliable: Japan 137 M, Tokyo 21.6 M — and is not used.)

Steps
1. `dec.py` — district centroids (adm2.json); `dec2.py` — district outlines from the z8 tiles.
2. `regions.py world.json reg.pkl` — game regions as polygons; `join.py` — centroid fallback assignment.
3. `build.py` — country groups (overseas departments with France, Åland with Finland, Hong Kong and Macau
   apart from China, disputed Kashmir zones with their administering country…), district -> regions by
   overlap (slivers dropped; a district mostly in one region goes there whole; a split district by area x
   population density; only regions of the district's own country), population scaling.
4. `hrsl.py` — HRSL district populations -> regions (one-to-one where a district matches a region,
   otherwise by overlap; enclaved cities by density); `pop2020.py` — final populations (HRSL / official /
   census shares, scaled to the World Bank 2020 totals).
   Wikidata nominal GDP 2020 (else 2019 / 2021) replaces memory figures where present (China matched them
   to the unit, Canada within ~4 %).
   Order: f2020.py -> build.py -> ne_match.py -> wd.py -> wd_apply.py -> gdp_official.py -> hrsl.py -> pop2020.py -> write.py.
5. `write.py` — writes the figures into the map files and nations.json (also fixes two region names:
   Altai Krai and Kyiv Oblast carried their neighbours' names).

Nations that hold part of another country (DNR/LNR, Somaliland, SDF, RSF, M23…) get the figures of the
regions they hold, so their parent country's total is lower than the World Bank figure by that much.
