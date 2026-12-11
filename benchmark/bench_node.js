// Node.js benchmark: the same algorithms as bench_goon.goon and bench_python.py.
//
//   node bench_node.js
//
// Every algorithm prints two lines:
//   T.<name>=<milliseconds>   wall-clock time
//   C.<name>=<value>          a correctness value

function timed(name, action) {
    const start = process.hrtime.bigint();
    const value = action();
    const elapsed = Number(process.hrtime.bigint() - start) / 1e6;
    console.log(`T.${name}=${elapsed.toFixed(3)}`);
    console.log(`C.${name}=${value}`);
}

function fib(n) {
    let a = 0, b = 1;
    for (let i = 0; i < n; i++) {
        const t = (a + b) % 1000000;
        a = b;
        b = t;
    }
    return a;
}
timed("fib", () => fib(50000));

function bubbleSort(n) {
    const arr = [];
    for (let i = 0; i < n; i++) arr.push(n - i);
    for (let i = 0; i < n; i++) {
        for (let j = 0; j < n - i - 1; j++) {
            if (arr[j] > arr[j + 1]) {
                const t = arr[j];
                arr[j] = arr[j + 1];
                arr[j + 1] = t;
            }
        }
    }
    return arr[0];
}
timed("bubble", () => bubbleSort(2000));

function matMul(n) {
    const a = [], b = [], c = [];
    for (let i = 0; i < n; i++) {
        a.push(Array(n).fill(1));
        b.push(Array(n).fill(1));
        c.push(Array(n).fill(0));
    }
    for (let i = 0; i < n; i++) {
        for (let j = 0; j < n; j++) {
            let s = 0;
            for (let k = 0; k < n; k++) s += a[i][k] * b[k][j];
            c[i][j] = s;
        }
    }
    return c[0][0];
}
timed("matmul", () => matMul(100));

function countPrimes(limit) {
    let count = 0;
    for (let n = 2; n < limit; n++) {
        let prime = true;
        for (let d = 2; d * d <= n; d++) {
            if (n % d === 0) { prime = false; break; }
        }
        if (prime) count++;
    }
    return count;
}
timed("primes", () => countPrimes(10000));

function stringLen() {
    let s = "";
    for (let i = 0; i < 5000; i++) s = s + "x";
    return s.length;
}
timed("str", stringLen);
