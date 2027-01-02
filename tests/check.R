out <- Sys.getenv('RDS_OUTPUT', 'build')
a <- readRDS('tests/lm.rds')
b <- readRDS(file.path(out,'lm.rds'))
z <- data.frame(wt=c(1.7,3.2))
stopifnot(identical(class(a),class(b)), identical(coef(a),coef(b)),
          identical(summary(a)$coefficients,summary(b)$coefficients),
          identical(predict(a,z),predict(b,z)), identical(residuals(a),residuals(b)),
          identical(readRDS('tests/frame.rds'),readRDS(file.path(out,'frame.rds'))))
d <- readRDS(file.path(out,'sql.rds'))
stopifnot(is.data.frame(d), identical(names(d), c('id','x','ok','txt')),
          identical(d$id,c(7L,NA_integer_,0L)), identical(d$x,c(NA_real_,NaN,1.25)),
          identical(d$ok,c(TRUE,FALSE,NA)), identical(d$txt,c('甲',NA_character_,'')),
          identical(readRDS(file.path(out,'seq.rds'))$V1,0:4999),
          identical(readRDS(file.path(out,'zero.rds'))$V1,integer()))
for (key in c('ts','mts')) {
  actual <- readRDS(file.path(out,paste0(key,'.rds')))
  expected <- if (key == 'ts') ts(as.double(1:5000), start=c(2024,12), frequency=12) else
    ts(cbind(a=c(3,NA,4),b=c(8,7.5,9)), start=c(2024,4), frequency=4)
  stopifnot(identical(actual,expected), identical(time(actual),time(expected)),
            identical(cycle(actual),cycle(expected)), identical(diff(actual),diff(expected)))
}
missing_ts <- readRDS(file.path(out,'missing.rds'))
stopifnot(identical(missing_ts,ts(cbind(V1=c(NA,3),V2=c(NaN,4)),start=2024,frequency=4)))
