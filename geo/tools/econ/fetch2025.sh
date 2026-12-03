#!/bin/sh
# Downloads the 2025 economy of every country for y2025.py: IMF DataMapper (WEO and Fiscal Monitor, October
# 2026; Public Finances in Modern History) and World Bank WDI, one file per indicator (per year for the WB).
IMF=${1:-/tmp/imf}; WB=${2:-/tmp/wb}
mkdir -p "$IMF" "$WB"
for ind in NGDPD NGDPDPC PPPPC NGDP_RPCH PCPIPCH LUR LP GGXWDG_NGDP GGXCNL_NGDP BCA_NGDPD GGR_G01_GDP_PT G_X_G01_GDP_PT G_XWDG_G01_GDP_PT GGXONLB_G01_GDP_PT ie d; do
  curl -s -m 120 -o "$IMF/$ind.json" "https://www.imf.org/external/datamapper/api/v1/$ind"
done
for ind in SL.UEM.TOTL.ZS MS.MIL.XPND.GD.ZS SP.POP.65UP.TO.ZS SP.POP.0014.TO.ZS SP.DYN.CBRT.IN SP.DYN.CDRT.IN NE.GDI.TOTL.ZS FI.RES.TOTL.CD SI.POV.GINI SP.POP.TOTL; do
  for y in 2019 2020 2021 2022 2023 2024 2025; do
    for t in 1 2 3 4; do
      curl -s -m 150 -o "$WB/$ind.$y.json" "https://api.worldbank.org/v2/country/all/indicator/$ind?format=json&date=$y&per_page=400" && python3 -c "import json,sys;json.load(open(sys.argv[1]))" "$WB/$ind.$y.json" 2>/dev/null && break
    done
  done
done
