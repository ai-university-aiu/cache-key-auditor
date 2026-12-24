import csv
from datetime import date as calendar_date

today = calendar_date.today().isoformat()
with open("data/rows.csv") as source, open("data/today.csv", "w") as sink:
    for row in csv.reader(source):
        if row[0] == today:
            csv.writer(sink).writerow(row)
