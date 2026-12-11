import time


def timed(name, action):
    start = time.perf_counter()
    value = action()
    elapsed = (time.perf_counter() - start) * 1000
    print(f"T.{name}={elapsed:.3f}")
    print(f"C.{name}={value}")


def fib(n):
    a, b = 0, 1
    for _ in range(n):
        a, b = b, (a + b) % 1000000
    return a


timed("fib", lambda: fib(50000))


def bubble_sort(n):
    arr = list(range(n, 0, -1))
    for i in range(n):
        for j in range(n - i - 1):
            if arr[j] > arr[j + 1]:
                arr[j], arr[j + 1] = arr[j + 1], arr[j]
    return arr[0]


timed("bubble", lambda: bubble_sort(2000))


def mat_mul(n):
    a = [[1] * n for _ in range(n)]
    b = [[1] * n for _ in range(n)]
    c = [[0] * n for _ in range(n)]
    for i in range(n):
        for j in range(n):
            s = 0
            for k in range(n):
                s += a[i][k] * b[k][j]
            c[i][j] = s
    return c[0][0]


timed("matmul", lambda: mat_mul(100))


def count_primes(limit):
    count = 0
    for n in range(2, limit):
        prime = True
        d = 2
        while d * d <= n:
            if n % d == 0:
                prime = False
                break
            d += 1
        if prime:
            count += 1
    return count


timed("primes", lambda: count_primes(10000))


def string_len():
    s = ""
    for _ in range(5000):
        s = s + "x"
    return len(s)


timed("str", string_len)
