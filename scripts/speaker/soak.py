"""Sample one active PlainApp Wi-Fi speaker stream on macOS and Android."""
import argparse
import csv
import re
import subprocess
import time


def read(*args):
    return subprocess.check_output(args, text=True, timeout=8)


def sample(args):
    def adb(cmd):
        return read('adb', '-s', args.serial, 'shell', cmd)

    pid = int(adb(f'pidof {args.package}'))
    status = adb(f'cat /proc/{pid}/status; dumpsys media.aaudio')
    uid = re.search(r'Uid:\s+(\d+)', status)[1]
    rss = int(re.search(r'VmRSS:\s+(\d+)', status)[1])
    handles = re.search(rf'client: pid = {pid} has 1 streams\s+stream: (\w+)', status)
    if not handles:
        raise ValueError('Expected one active AAudio stream for this process')
    stream = handles[1]
    line, = [line.split() for line in status.splitlines()
             if line.split()[:2] == [stream, uid]]
    if line[3] != 'yes' or line[4] != '4':
        raise ValueError('AAudio stream not running')
    rows = read('nettop', '-p', args.mac_pid, '-n', '-L', '1', '-J',
                'bytes_in,bytes_out,re-tx,rtt_avg').splitlines()
    row, = [x.split(',') for x in rows if args.endpoint in x.split(',')[0]]
    return [pid, stream, *map(int, line[6:13]), rss, int(row[2]), int(row[3]),
            float(row[4].split()[0])]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ['serial', 'mac-pid', 'endpoint', 'csv']:
        parser.add_argument('--' + key, required=True)
    parser.add_argument('--package', default='com.ismartcoding.plain.debug')
    parser.add_argument('--seconds', type=int, default=1800)
    args = parser.parse_args()
    with open(args.csv, 'x', newline='') as f:
        writer = csv.writer(f)
        writer.writerow('elapsed,pid,stream,burst,channels,capacity,written,read,available,xruns,rss_kb,bytes_out,retransmitted,rtt_ms'.split(','))
        start = time.monotonic()
        tick = 0
        while True:
            elapsed = time.monotonic() - start
            try:
                row = sample(args)
                writer.writerow([round(elapsed, 3), *row])
                f.flush()
                if tick % 12 == 0:
                    print(round(elapsed), row, flush=True)
            except (ValueError, TypeError, IndexError, subprocess.SubprocessError) as error:
                print(round(elapsed), error, flush=True)
            if elapsed >= args.seconds:
                break
            tick += 1
            time.sleep(max(0, start + min(args.seconds, tick * 5) - time.monotonic()))


if __name__ == '__main__':
    main()
